//! `DataLabels`, `DataLabel`, `Legend` and `LegendEntry`.

use super::part::{add_common, add_delete, add_font, add_orientation, add_place, add_text, ChartPart, PartOf};
use super::{kinds, listed, place_of, unable, ChartOwner};
use ferroui_drawingml::xml::Named;
use ferroui_openxml::xml::{Element, Node};
use ferroui_openxml::Ns;
use ferroui_openxml_charts::edit::{set_value, LabelContent};
use ferroui_openxml_charts::model::{LabelFormat, LabelPosition};
use ferroui_openxml_charts::{ChartSpace, Part};
use ferroui_visualbasic_runtime::{Call, CallKind, ClassBuilder, Fault, HostObject, Library, Object, Outcome, Value};
use std::rc::Rc;

/// `ApplyDataLabels`, which charts, series and points have.
pub(super) const APPLY: &str = "ApplyDataLabels([Type As Long = 2], [LegendKey], [AutoText], [HasLeaderLines], \
     [ShowSeriesName], [ShowCategoryName], [ShowValue], [ShowPercentage], [ShowBubbleSize], [Separator])";

/// What labels are to show.
pub(super) struct Wanted {
    content: Option<LabelContent>,
    separator: Option<String>,
}

pub(super) fn wanted(call: &mut Call<'_>) -> Outcome<Wanted> {
    let none = LabelContent { value: false, category: false, series: false, percent: false, size: false, key: false };
    let content = match call.long_or(0, 2)? {
        -4142 => None,
        2 => Some(LabelContent { value: true, ..none }),
        3 => Some(LabelContent { percent: true, ..none }),
        4 => Some(LabelContent { category: true, ..none }),
        5 => Some(LabelContent { category: true, percent: true, ..none }),
        6 => Some(LabelContent { size: true, ..none }),
        _ => return Err(Fault::argument()),
    };
    let content = match content {
        Some(known) => Some(LabelContent {
            key: call.flag_or(1, known.key)?,
            series: call.flag_or(4, known.series)?,
            category: call.flag_or(5, known.category)?,
            value: call.flag_or(6, known.value)?,
            percent: call.flag_or(7, known.percent)?,
            size: call.flag_or(8, known.size)?,
        }),
        None => None,
    };
    Ok(Wanted { content, separator: call.optional_text(9)?.map(|text| text.to_str()) })
}

/// Reads one of the things that a label can show.
type Shown = fn(&LabelContent) -> bool;

const FLAGS: [(&str, Shown); 6] = [
    ("showLegendKey", |content| content.key),
    ("showVal", |content| content.value),
    ("showCatName", |content| content.category),
    ("showSerName", |content| content.series),
    ("showPercent", |content| content.percent),
    ("showBubbleSize", |content| content.size),
];

fn set_separator(labels: &mut Element, separator: Option<&str>) {
    labels.children.retain(|node| !matches!(node, Node::Element(child) if child.local == "separator"));
    if let Some(separator) = separator {
        labels.push(Element::new(Ns::C, "separator").with_text(separator));
    }
}

impl Wanted {
    /// Shows the labels of a series, or the one of a point.
    pub fn apply(&self, labels: &ChartPart) -> Outcome<()> {
        if let PartOf::Label(index, _) = labels.of {
            return match self.content {
                Some(content) => {
                    show_one(labels, index)?;
                    labels.change_labels(|label| {
                        FLAGS
                            .iter()
                            .for_each(|(name, is_on)| set_value(label, name, Some(if is_on(&content) { "1" } else { "0" })));
                        if let Some(separator) = &self.separator {
                            set_separator(label, Some(separator));
                        }
                    })?;
                    Ok(())
                }
                None => labels.edit(|editor, _, part| editor.delete(part)).map(drop),
            };
        }
        labels.edit_series(|editor, number| {
            editor.set_labels(Some(number), self.content, None);
            true
        })?;
        if let (Some(separator), Some(_)) = (&self.separator, self.content) {
            labels.change_labels(|labels| set_separator(labels, Some(separator)))?;
        }
        Ok(())
    }
}

/// Makes the label of a point, also where its series shows none.
pub(super) fn show_one(label: &ChartPart, index: u32) -> Outcome<()> {
    let space = label.space()?;
    let spot = label.spot(&space)?;
    let has_labels = space.series_at(spot.group, spot.series).is_some_and(|series| series.labels.is_some());
    if !has_labels {
        let none = LabelContent { value: false, category: false, series: false, percent: false, size: false, key: false };
        ChartPart::new(&label.chart, PartOf::Labels(index)).edit_series(|editor, number| {
            editor.set_labels(Some(number), Some(none), None);
            true
        })?;
    }
    // A label that was taken away says so.
    label.edit(|editor, _, part| editor.change_element(part, |own| set_value(own, "delete", None)))?;
    Ok(())
}

impl ChartPart {
    /// What a label says of itself, over what the labels of its series say.
    fn label_format(&self) -> Outcome<LabelFormat> {
        let space = self.space()?;
        let spot = self.spot(&space)?;
        let labels = space.series_at(spot.group, spot.series).and_then(|series| series.labels.clone());
        let labels = labels.ok_or_else(|| super::failed("The series has no data labels."))?;
        let shared = labels.format.clone();
        let PartOf::Label(_, point) = self.of else { return Ok(shared) };
        let Some(own) = labels.points.iter().find(|own| own.index as usize == point) else { return Ok(shared) };
        let own = own.format.clone();
        Ok(LabelFormat {
            is_deleted: own.is_deleted,
            position: own.position.or(shared.position),
            shows_key: own.shows_key.or(shared.shows_key),
            shows_value: own.shows_value.or(shared.shows_value),
            shows_category: own.shows_category.or(shared.shows_category),
            shows_series: own.shows_series.or(shared.shows_series),
            shows_percent: own.shows_percent.or(shared.shows_percent),
            shows_size: own.shows_size.or(shared.shows_size),
            shows_range: own.shows_range.or(shared.shows_range),
            separator: own.separator.or(shared.separator),
            number_format: own.number_format.or(shared.number_format),
            properties: own.properties.or(shared.properties),
            text: own.text.or(shared.text),
        })
    }
}

/// What labels have, all together and each by itself.
fn add_content(class: &mut ClassBuilder<'_, ChartPart>) {
    type Flag = (&'static str, &'static str, fn(&LabelFormat) -> Option<bool>);
    const SHOWN: [Flag; 6] = [
        ("ShowLegendKey", "showLegendKey", |own| own.shows_key),
        ("ShowValue", "showVal", |own| own.shows_value),
        ("ShowCategoryName", "showCatName", |own| own.shows_category),
        ("ShowSeriesName", "showSerName", |own| own.shows_series),
        ("ShowPercentage", "showPercent", |own| own.shows_percent),
        ("ShowBubbleSize", "showBubbleSize", |own| own.shows_size),
    ];
    for (name, element, read) in SHOWN {
        class.member(CallKind::Get, format!("{name} As Boolean"), move |call| {
            Ok(Value::Boolean(read(&super::part::this(call)?.label_format()?).unwrap_or(false)))
        });
        class.member(CallKind::Let, format!("{name}(Value As Boolean)"), move |call| {
            let value = if call.flag(0)? { "1" } else { "0" };
            super::part::this(call)?.change_labels(|labels| set_value(labels, element, Some(value)))?;
            Ok(Value::Empty)
        });
    }
    fn set_number_format(this: &ChartPart, code: Option<&str>) -> Outcome<()> {
        this.change_labels(|labels| {
            labels.children.retain(|node| !matches!(node, Node::Element(child) if child.local == "numFmt"));
            labels.push(
                Element::new(Ns::C, "numFmt")
                    .with_attr("formatCode", code.unwrap_or("General"))
                    .with_attr("sourceLinked", if code.is_some() { "0" } else { "1" }),
            );
        })
        .map(drop)
    }
    class
        .get("ShowRange As Boolean", |_, this| Ok(Value::Boolean(this.label_format()?.shows_range.unwrap_or(false))))
        .get("Separator As Variant", |_, this| match this.label_format()?.separator {
            Some(separator) => Ok(Value::text(&*separator)),
            None => Ok(Value::Long(1)),
        })
        .set("Separator(Value As Variant)", |call, this| {
            let separator = match call.plain(0)? {
                Value::String(text) => Some(text.to_str()),
                _ => None,
            };
            this.change_labels(|labels| set_separator(labels, separator.as_deref())).map(drop)
        })
        .get("Position As XlDataLabelPosition", |_, this| match this.label_format()?.position {
            Some(position) => Ok(kinds::number(&kinds::LABEL_PLACES, &position)),
            None => Ok(kinds::number(&kinds::LABEL_PLACES, &LabelPosition::OutsideEnd)),
        })
        .set("Position(Value As XlDataLabelPosition)", |call, this| {
            let position = kinds::of_number(&kinds::LABEL_PLACES, call.long(0)?)?;
            let space = this.space()?;
            let spot = this.spot(&space)?;
            let kind = super::chart::group_kinds(&*this.chart)?.get(spot.group).copied().flatten();
            if !kind.is_some_and(|kind| kind.label_positions().contains(&position)) {
                return Err(unable("Position", this.class_name()));
            }
            this.change_labels(|labels| set_value(labels, "dLblPos", Some(position.name()))).map(drop)
        })
        .get("NumberFormat As String", |_, this| {
            Ok(Value::text(this.label_format()?.number_format.as_deref().unwrap_or("General")))
        })
        .set("NumberFormat(Value As String)", |call, this| set_number_format(this, Some(&call.string(0)?)))
        .get("NumberFormatLocal As Variant", |_, this| {
            Ok(Value::text(this.label_format()?.number_format.as_deref().unwrap_or("General")))
        })
        .set("NumberFormatLocal(Value As Variant)", |call, this| set_number_format(this, Some(&call.string(0)?)))
        .get("NumberFormatLinked As Boolean", |_, this| Ok(Value::Boolean(this.label_format()?.number_format.is_none())))
        .set(
            "NumberFormatLinked(Value As Boolean)",
            |call, this| {
                if call.flag(0)? {
                    set_number_format(this, None)
                } else {
                    Ok(())
                }
            },
        )
        .get("AutoText As Boolean", |_, _| Ok(Value::TRUE))
        .set("AutoText(Value As Boolean)", |call, this| {
            if call.flag(0)? {
                this.change_labels(|labels| {
                    labels.children.retain(|node| !matches!(node, Node::Element(child) if child.local == "tx"));
                })?;
            }
            Ok(())
        });
}

/// The entries of the legend that are there, by their numbers in the file.
fn entries(space: &ChartSpace) -> Vec<u32> {
    let Some(legend) = &space.chart.legend else { return Vec::new() };
    let groups = &space.chart.plot.groups;
    let count = match &groups[..] {
        // A pie names its parts.
        [group] if group.varies_colors && group.series.len() == 1 => group.series[0].values.values.len(),
        _ => space.series().count() + space.series().map(|(_, series)| series.trendlines.len()).sum::<usize>(),
    };
    let is_gone = |index: u32| legend.entries.iter().any(|entry| entry.index == index && entry.is_deleted);
    (0..count as u32).filter(|index| !is_gone(*index)).collect()
}

struct LegendEntries(Rc<dyn ChartOwner>);

impl HostObject for LegendEntries {
    fn class(&self) -> (&'static str, &'static str) {
        (self.0.library(), "LegendEntries")
    }
}

impl LegendEntries {
    fn all(&self) -> Outcome<Vec<Value>> {
        let entry = |index| Object::new(ChartPart::new(&self.0, PartOf::Plain(Part::LegendEntry(index)))).into();
        Ok(entries(&*self.0.space()?).into_iter().map(entry).collect())
    }

    fn item(&self, call: &mut Call<'_>) -> Outcome {
        let mut all = self.all()?;
        let at = place_of(call, 0, &vec![String::new(); all.len()])?;
        Ok(all.swap_remove(at))
    }
}

pub(super) fn add(library: &mut Library) {
    library.class::<ChartPart>("DataLabels", |class| {
        add_common(class);
        add_delete(class);
        add_font(class);
        add_orientation(class);
        add_content(class);
        fn points(this: &ChartPart) -> Outcome<Vec<Value>> {
            let space = this.space()?;
            let (spot, index) = (this.spot(&space)?, this.index()?);
            let count = space.series_at(spot.group, spot.series).map_or(0, |series| series.values.values.len());
            Ok((0..count).map(|point| this.object(PartOf::Label(index, point))).collect())
        }
        class
            .get("Name As String", |_, _| Ok(Value::text("DataLabels")))
            .get("Count As Long", |_, this| Ok(Value::Long(points(this)?.len() as i32)))
            .function("Item(Index) As DataLabel", |call, this| {
                let mut all = points(this)?;
                let at = place_of(call, 0, &vec![String::new(); all.len()])?;
                Ok(all.swap_remove(at))
            })
            .is_default()
            .items(|_, this| Ok(listed(points(this)?)))
            .method("Propagate(Index)", |_, _| Ok(()));
    });
    library.class::<ChartPart>("DataLabel", |class| {
        add_common(class);
        add_delete(class);
        add_text(class);
        add_content(class);
        add_place(class, false);
        class.get("Name As String", |_, this| {
            Ok(Value::text(match this.of {
                PartOf::Label(index, point) => format!("Text S{}P{}", index + 1, point + 1),
                _ => "Trendline Label".to_owned(),
            }))
        });
    });
    library.class::<LegendEntries>("LegendEntries", |class| {
        class
            .get("Application As Object", |_, this| Ok(this.0.application().into()))
            .get("Parent As Object", |_, this| Ok(Object::new(ChartPart::new(&this.0, PartOf::Plain(Part::Legend))).into()))
            .get("Count As Long", |_, this| Ok(Value::Long(this.all()?.len() as i32)))
            .function("Item(Index) As LegendEntry", |call, this| this.item(call))
            .is_default()
            .items(|_, this| Ok(listed(this.all()?)));
    });
    library.class::<ChartPart>("LegendEntry", |class| {
        add_common(class);
        add_delete(class);
        add_font(class);
        add_place(class, false);
        class
            .get("Index As Long", |_, this| {
                let all = entries(&*this.space()?);
                let at = all.iter().position(|index| this.of == PartOf::Plain(Part::LegendEntry(*index)));
                Ok(Value::Long(at.map_or(0, |at| at as i32 + 1)))
            })
            .get("LegendKey As Object", |_, this| {
                // The key has the look of the series.
                let PartOf::Plain(Part::LegendEntry(at)) = this.of else { return Err(Fault::error(438)) };
                let order = super::series::ordered(&*this.space()?);
                let index = order.get(at as usize).copied().ok_or_else(|| Fault::error(9))?;
                Ok(this.object(PartOf::Series(index)))
            });
    });
    library.class::<ChartPart>("Legend", |class| {
        add_common(class);
        add_delete(class);
        add_font(class);
        class
            .get("Name As String", |_, _| Ok(Value::text("Legend")))
            .get("Position As XlLegendPosition", |_, this| {
                let space = this.space()?;
                let legend = space.chart.legend.as_ref().ok_or_else(|| Fault::error(91))?;
                Ok(kinds::number(&kinds::LEGEND_PLACES, &legend.position))
            })
            .set("Position(Value As XlLegendPosition)", |call, this| {
                let position = kinds::of_number(&kinds::LEGEND_PLACES, call.long(0)?)?;
                this.set("Position", |editor, _, _| {
                    editor.set_legend(Some(position));
                    true
                })
            })
            .get("IncludeInLayout As Boolean", |_, this| {
                Ok(Value::Boolean(!this.space()?.chart.legend.as_ref().is_some_and(|legend| legend.is_overlay)))
            })
            .set("IncludeInLayout(Value As Boolean)", |call, this| {
                let is_over = !call.flag(0)?;
                this.set("IncludeInLayout", |editor, _, part| editor.set_overlay(part, is_over))
            })
            .function("LegendEntries([Index]) As Object", |call, this| {
                let all = LegendEntries(this.chart.clone());
                if call.has(0) {
                    all.item(call)
                } else {
                    Ok(Object::new(all).into())
                }
            })
            .function("Clear As Variant", |_, this| {
                this.edit(|editor, _, part| editor.delete(part))?;
                Ok(Value::TRUE)
            });
        add_place(class, false);
    });
}
