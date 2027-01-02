use super::*;
use crate::icon_names;
use ferroui_drawingml::color::DrawingColor;
use ferroui_openxml::Element;
use ferroui_openxml_charts::edit::{create, series_of_table, SeriesIn};
use ferroui_openxml_charts::model::LegendPosition;
use ferroui_openxml_charts::{data::WorkbookData, sample_workbook, ChartColors, Defaults, Place};
use ferroui_spreadsheet_core::CalculationEnvironment;

const COLUMNS: ChartKind = ChartKind::Column(Stacking::None);

fn markup(kind: ChartKind) -> Element {
    let (workbook, range) = sample_workbook(kind);
    let environment = CalculationEnvironment::default();
    let sheet = workbook.sheet_at(0).unwrap().id;
    let data = WorkbookData { workbook: &workbook, environment: &environment, sheet };
    create(kind, &series_of_table(data, range, kind, SeriesIn::Columns), Place::Slide, workbook.dates)
}

fn read(markup: &Element) -> ChartSpace {
    ChartSpace::read(markup, Defaults::Later).unwrap()
}

/// The chart after a choice.
fn after(markup: &Element, choice: &ChartChoice) -> Element {
    let mut markup = markup.clone();
    let space = read(&markup);
    let mut chart = ChartEditor::new(&mut markup, Place::Slide).unwrap();
    choice.apply(&space, &mut chart);
    markup
}

#[test]
fn kinds_are_read_from_the_model_as_they_were_made() {
    for kind in ChartKind::ALL.iter().copied() {
        let mut seen = kinds_of(&read(&markup(kind)));
        seen.dedup();
        match kind {
            // Its volume is a group of columns.
            ChartKind::Stock { has_open, has_volume: true } => {
                assert_eq!(seen, [COLUMNS, ChartKind::Stock { has_open, has_volume: false }]);
            }
            ChartKind::Bubble3D => assert_eq!(seen, [ChartKind::Bubble]),
            _ => assert_eq!(seen, [kind], "{}", kind.name()),
        }
    }
}

#[test]
fn every_choice_of_an_element_is_on_afterwards() {
    for kind in ChartKind::ALL.iter().copied().filter(|kind| *kind != ChartKind::Bubble3D) {
        let markup = markup(kind);
        let elements = chart_elements(&read(&markup), None);
        assert!(!elements.is_empty(), "{}", kind.name());
        for (number, element) in elements.iter().enumerate() {
            assert!(icon_names().any(|name| name == element.icon), "{}", element.icon);
            for (index, choice) in element.choices.iter().enumerate() {
                let changed = after(&markup, choice);
                let now = &chart_elements(&read(&changed), None);
                // An axis that is hidden has no title any more, so an element can be gone.
                let Some(now) = now.iter().find(|now| now.name == element.name) else { continue };
                let is_choice = element.choices[0].name == "None";
                let wanted = is_choice || !choice.is_on;
                let is_content = choice.is_on && is_choice && index > 0 && element.name == "Data Labels";
                if is_content {
                    continue;
                }
                let text = format!("{}: {} {}: {}", kind.name(), number, element.name, choice.name);
                assert_eq!(now.choices[index].is_on, wanted, "{text}");
                if is_choice {
                    assert_eq!(now.is_shown, index > 0, "{text}");
                }
            }
        }
    }
}

#[test]
fn a_selected_series_gets_its_own_trendline_and_labels() {
    let markup = markup(COLUMNS);
    let part = Some(Part::Point { group: 0, series: 2, point: 1 });
    let elements = chart_elements(&read(&markup), part);
    let element = |name: &str| elements.iter().find(|element| element.name == name).unwrap();
    let choice = element("Trendline").choices.iter().find(|choice| choice.name == "Linear Forecast").unwrap();
    let changed = after(&markup, choice);
    let lines: Vec<usize> = read(&changed).series().map(|(_, series)| series.trendlines.len()).collect();
    assert_eq!(lines, [0, 0, 1]);
    let choice = element("Data Labels").choices.iter().find(|choice| choice.name == "Outside End").unwrap();
    let changed = after(&markup, choice);
    let labels: Vec<bool> = read(&changed).series().map(|(_, series)| series.labels.is_some()).collect();
    assert_eq!(labels, [false, false, true]);
}

#[test]
fn layouts_show_and_hide_elements() {
    for kind in ChartKind::ALL.iter().copied() {
        let markup = markup(kind);
        let layouts = chart_layouts(&read(&markup));
        assert!(layouts.len() >= 6, "{}", kind.name());
        let all: Vec<Element> = layouts.iter().map(|layout| after(&markup, layout)).collect();
        for (index, layout) in all.iter().enumerate() {
            read(layout);
            assert!(!all[..index].contains(layout), "{}: {} is there twice", kind.name(), index + 1);
        }
    }
    let changed = after(&markup(COLUMNS), &chart_layouts(&read(&markup(COLUMNS)))[1]);
    let space = read(&changed);
    assert_eq!(space.chart.legend.map(|legend| legend.position), Some(LegendPosition::Top));
}

#[test]
fn a_style_keeps_the_colors_and_a_palette_the_style() {
    let palette = ChartColors::ALL.len() - 1;
    for kind in [COLUMNS, ChartKind::Pie, ChartKind::Line { stacking: Stacking::None, has_markers: true }] {
        let first = markup(kind);
        assert!(chart_colors(&read(&first))[0].1.is_on, "{}", kind.name());
        let colored = after(&first, &chart_colors(&read(&first))[palette].1);
        assert!(chart_colors(&read(&colored))[palette].1.is_on, "{}", kind.name());
        for style in chart_styles(&read(&colored)) {
            let styled = after(&colored, &style);
            let on: Vec<usize> = chart_colors(&read(&styled))
                .iter()
                .enumerate()
                .filter(|(_, (_, choice))| choice.is_on)
                .map(|(index, _)| index)
                .collect();
            assert_eq!(on, [palette], "{}: {}", kind.name(), style.name);
            assert_eq!(after(&styled, &style), styled, "{}: {} again", kind.name(), style.name);
        }
    }
}

#[test]
fn pictures_of_kinds_have_no_texts() {
    let families = chart_families();
    assert_eq!(families.iter().map(|family| family.kinds.len()).sum::<usize>(), ChartKind::ALL.len());
    for family in &families {
        assert!(icon_names().any(|name| name == family.icon), "{}", family.icon);
        for kind in &family.kinds {
            let chart = sample_chart(*kind, false).unwrap();
            assert!(chart.chart.title.is_none() && chart.chart.legend.is_none(), "{}", kind.name());
            assert!(chart.series().count() > 0);
        }
    }
    let tile = colors_tile("Colors", ChartColors::default(), &|_: &DrawingColor| {
        ferroui_drawingml::color::Rgba::from_rgb(0x00FF_0000)
    });
    assert_eq!(tile.name, "Colors");
}

#[test]
fn parts_have_names() {
    let space = read(&markup(COLUMNS));
    let axis = axis_names(&space)[1].1.id;
    let names = [Part::Axis(axis), Part::MajorGrid(axis), Part::Series { group: 0, series: 1 }, Part::Title]
        .map(|part| chart_part_name(&space, part));
    let wanted =
        ["Vertical (Value) Axis", "Vertical (Value) Axis Major Gridlines", "Series \"Series 2\"", "Chart Title"];
    assert_eq!(names, wanted);
}
