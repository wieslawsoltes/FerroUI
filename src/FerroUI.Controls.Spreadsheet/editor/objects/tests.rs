//! Tests of the selected shapes and parts of charts, and of the panes beside the cells.

use crate::charts::{chart_of, object_of};
use crate::commands::EditorCommand as C;
use crate::editor::SpreadsheetEditor;
use crate::tests::{cell, range, run, session_with, settle, window_with, Stage, CONTROL, NONE};
use ferroui_base::input::Key;
use ferroui_base::{ObjectType, Point, Ref, Visual};
use ferroui_controls::primitives::ToggleButton;
use ferroui_controls::{Expander, NumericUpDown};
use ferroui_controls_office::PaletteColor;
use ferroui_drawingml::color::{SchemeColor, SchemeSlot};
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::line::Line;
use ferroui_drawingml::properties::ShapeProperties;
use ferroui_drawingml::text::TextAlignment;
use ferroui_openxml_charts::{ChartKind, Part};
use ferroui_spreadsheet_core::drawing::Drawing;

fn stage() -> (Stage<SpreadsheetEditor>, u32, u32) {
    let session = session_with(&[
        ("A1", "Fruit"),
        ("B1", "North"),
        ("C1", "South"),
        ("A2", "Plums"),
        ("B2", "8"),
        ("C2", "4"),
        ("A3", "Pears"),
        ("B3", "3"),
        ("C3", "5"),
    ]);
    let control = SpreadsheetEditor::new();
    control.set_session(Some(&session));
    let window = window_with(control.clone(), 1300.0, 900.0);
    let last = || session.read_sheet(|_, sheet| sheet.drawings.last().unwrap().id).unwrap();
    session.select(&[range("A1:C3")], cell("A1"));
    assert!(control.insert_chart(ChartKind::ALL[0]));
    let chart = last();
    control.grid().select_drawings(&[]);
    session.select(&[range("K20")], cell("K20"));
    assert!(control.insert_shape("rect"));
    let shape = last();
    control.grid().select_drawings(&[]);
    settle();
    (Stage { window, control, session }, chart, shape)
}

impl Stage<SpreadsheetEditor> {
    fn run(&self, command: C) -> bool {
        let done = self.control.execute(command);
        settle();
        done
    }

    fn drawing(&self, id: u32) -> Drawing {
        let find = |sheet: &ferroui_spreadsheet_core::Worksheet| sheet.drawings.iter().find(|own| own.id == id).cloned();
        self.session.read_sheet(|_, sheet| find(sheet)).flatten().expect("the drawing")
    }

    fn look(&self, id: u32) -> ShapeProperties {
        let drawing = self.drawing(id);
        let shape = object_of(&drawing).expect("markup").content();
        shape.child_local("spPr").map(ShapeProperties::read).unwrap_or_default()
    }

    fn part(&self) -> Option<Part> {
        self.control.grid().chart_part()
    }

    /// The middle of a part of the selected chart in the window.
    fn middle_of(&self, part: Part) -> Point {
        let grid = self.control.grid();
        let chart = grid.shown_chart().expect("a chart");
        let places = chart.painted.drawing.places(part);
        let area = places.first().and_then(|place| place.bounds()).unwrap_or_else(|| panic!("{part:?} is nowhere"));
        grid.translate_point(chart.frame.to_grid(area.center()), &self.window).unwrap()
    }

    fn undo_name(&self) -> Option<String> {
        self.session.read(|document| document.undo_names().next().map(str::to_owned))
    }
}

fn all_of<T: ObjectType>(root: &Visual) -> Vec<Ref<T>> {
    root.get_visual_descendants().filter_map(|visual| visual.cast::<T>()).collect()
}

const SERIES: Part = Part::Series { group: 0, series: 0 };
const POINT: Part = Part::Point { group: 0, series: 0, point: 0 };

#[test]
fn a_waterfall_has_totals() {
    run(|| {
        let (stage, ..) = stage();
        for kind in ChartKind::EXTENDED {
            stage.session.select(&[range("A1:B3")], cell("A1"));
            assert!(stage.control.insert_chart(*kind), "{}", kind.name());
            settle();
            // Each of them is drawn, and its options are in the pane.
            stage.control.set_shows_format_pane(true);
            stage.control.grid().select_chart_part(Some(SERIES));
            settle();
            assert!(stage.control.grid().shown_chart().is_some(), "{}", kind.name());
        }
        stage.session.select(&[range("A1:B3")], cell("A1"));
        assert!(stage.control.insert_chart(ChartKind::Waterfall));
        settle();
        let grid = stage.control.grid();
        assert!(!stage.control.status().unwrap().is_enabled(C::SetAsTotal));
        let last = Part::Point { group: 0, series: 0, point: 1 };
        grid.select_chart_part(Some(last));
        settle();
        let status = || stage.control.status().unwrap();
        assert!(status().is_enabled(C::SetAsTotal) && !status().is_checked(C::SetAsTotal));
        assert!(stage.run(C::SetAsTotal));
        assert!(status().is_checked(C::SetAsTotal) && stage.part() == Some(last));
        assert_eq!(stage.undo_name().as_deref(), Some("Set as Total"));
        assert!(stage.run(C::SetAsTotal));
        assert!(!status().is_checked(C::SetAsTotal));
        // The names of the other kinds are not those of a value.
        assert!(stage.control.insert_chart(ChartKind::Treemap));
        settle();
        for _ in 0..2 {
            assert!(stage.run(C::ChartDataLabels));
        }
        stage.close();
    });
}

#[test]
fn clicks_select_the_parts_of_a_chart() {
    run(|| {
        let (stage, chart, _) = stage();
        let grid = stage.control.grid();
        grid.select_drawings(&[chart]);
        settle();
        assert_eq!(stage.part(), None);
        let bar = stage.middle_of(POINT);
        stage.click_at(bar, NONE);
        assert_eq!(stage.part(), Some(SERIES));
        // At another place, so that it is not a double click.
        stage.click_at(Point::new(bar.x, bar.y + 20.0), NONE);
        assert_eq!(stage.part(), Some(POINT));
        // A double click opens the pane that formats it.
        assert!(!stage.control.shows_format_pane());
        stage.click_at(Point::new(bar.x, bar.y + 20.0), NONE);
        assert!(stage.control.shows_format_pane() && stage.part() == Some(POINT));
        stage.control.set_shows_format_pane(false);
        stage.control.focus_cells();
        settle();
        // The keys go on from there, and out again.
        stage.key(Key::Right, NONE);
        assert_eq!(stage.part(), Some(Part::Point { group: 0, series: 0, point: 1 }));
        stage.key(Key::Escape, NONE);
        assert_eq!((stage.part(), grid.selected_drawings()), (None, vec![chart]));
        stage.key(Key::Up, NONE);
        assert!(stage.part().is_some());
        stage.key(Key::Escape, NONE);
        stage.key(Key::Escape, NONE);
        assert!(grid.selected_drawings().is_empty());
        stage.close();
    });
}

#[test]
fn a_legend_is_dragged_and_deleted() {
    run(|| {
        let (stage, chart, _) = stage();
        let grid = stage.control.grid();
        grid.select_drawings(&[chart]);
        settle();
        stage.run(C::ChartLegend);
        let has_legend = |stage: &Stage<SpreadsheetEditor>| chart_of(&stage.drawing(chart)).unwrap().chart.legend.is_some();
        if !has_legend(&stage) {
            stage.run(C::ChartLegend);
        }
        assert!(has_legend(&stage));
        let anchor = stage.drawing(chart).anchor;
        let at = stage.middle_of(Part::Legend);
        stage.drag(at, Point::new(at.x - 60.0, at.y - 70.0), NONE);
        assert_eq!((stage.part(), stage.undo_name().as_deref()), (Some(Part::Legend), Some("Move Chart Element")));
        let moved = stage.middle_of(Part::Legend);
        assert!((moved.x - at.x + 60.0).abs() < 4.0 && (moved.y - at.y + 70.0).abs() < 4.0, "{at:?} {moved:?}");
        // The chart stays where it is.
        assert_eq!(stage.drawing(chart).anchor, anchor);
        stage.key(Key::Delete, NONE);
        assert!(!has_legend(&stage));
        assert_eq!((stage.part(), grid.selected_drawings()), (None, vec![chart]));
        stage.close();
    });
}

#[test]
fn commands_format_what_is_selected() {
    run(|| {
        let (stage, chart, shape) = stage();
        let style = stage.session.read_sheet(|_, sheet| sheet.style(cell("K20")));
        stage.control.grid().select_drawings(&[shape]);
        settle();
        // Without a text, there is nothing to make bold.
        stage.control.change_objects(|objects| {
            objects.change_texts("Text", &|body| *body = ferroui_drawingml::text::TextBody::new("Ready"));
        });
        settle();
        assert!(stage.run(C::Bold) && stage.run(C::AlignCenter));
        let text = object_of(&stage.drawing(shape)).unwrap().text().unwrap();
        assert_eq!(text.text(), "Ready");
        let objects = stage.control.objects().unwrap();
        assert_eq!(objects.characters().unwrap().bold, Some(true));
        assert_eq!(objects.text().unwrap().paragraphs[0].properties.alignment, Some(TextAlignment::Center));
        let status = stage.control.status().unwrap();
        assert!(status.is_checked(C::Bold) && status.is_checked(C::AlignCenter));
        stage.run(C::Bold);
        assert!(!stage.control.status().unwrap().is_checked(C::Bold));
        // The cell below it stays as it was.
        assert_eq!(stage.session.read_sheet(|_, sheet| sheet.style(cell("K20"))), style);

        // The names of the categories, with their axis.
        stage.control.grid().select_drawings(&[chart]);
        settle();
        let axis = chart_of(&stage.drawing(chart)).unwrap().chart.plot.axes[0].id;
        stage.control.grid().select_chart_part(Some(Part::Axis(axis)));
        assert!(stage.run(C::Italic));
        assert!(stage.control.status().unwrap().is_checked(C::Italic));
        stage.run(C::Undo);
        assert_eq!(stage.part(), Some(Part::Axis(axis)));
        assert!(!stage.control.status().unwrap().is_checked(C::Italic));
        stage.close();
    });
}

#[test]
fn fills_and_lines_are_of_the_selected_part() {
    run(|| {
        let (stage, chart, shape) = stage();
        let red = PaletteColor::Theme(SchemeColor::Slot(SchemeSlot::Accent2), 0);
        let solid = Fill::Solid(red.to_drawing().unwrap());
        stage.control.grid().select_drawings(&[chart]);
        settle();
        stage.control.grid().select_chart_part(Some(SERIES));
        assert!(stage.control.change_objects(|objects| objects.fill(&solid)));
        let space = chart_of(&stage.drawing(chart)).unwrap();
        assert_eq!(space.properties_of(SERIES).unwrap().fill.as_ref(), Some(&solid));
        assert!(space.properties_of(Part::ChartArea).unwrap().fill.as_ref() != Some(&solid));

        stage.control.grid().select_drawings(&[shape]);
        settle();
        let thick = |line: &mut Line| line.width = Some(38_100);
        assert!(stage.control.change_objects(|objects| objects.outline(&thick)));
        assert_eq!(stage.look(shape).line.unwrap().width, Some(38_100));
        assert_eq!(stage.undo_name().as_deref(), Some("Shape Outline"));
        stage.close();
    });
}

#[test]
fn the_format_pane_shows_what_is_selected() {
    run(|| {
        let (stage, chart, shape) = stage();
        let (control, grid) = (&stage.control, stage.control.grid());
        let sections = || {
            let pane = control.panes.format.get().expect("the pane").control().clone();
            let shown = all_of::<Expander>(&pane).into_iter().filter(|part| part.is_effectively_visible());
            let header = |part: Ref<Expander>| part.header().and_then(|header| header.downcast_ref::<String>().cloned());
            shown.filter_map(header).collect::<Vec<_>>()
        };
        grid.select_drawings(&[shape]);
        settle();
        // The keys that format cells format what is selected.
        stage.key(Key::D1, CONTROL);
        assert!(control.shows_format_pane() && !control.has_dialog());
        let of_shape = sections();
        for name in ["Size", "Properties", "Alt Text"] {
            assert!(of_shape.iter().any(|section| section == name), "no {name} in {of_shape:?}");
        }
        // A width that is typed in the pane is that of the shape.
        let pane = control.panes.format.get().unwrap().control().clone();
        let before = grid.size_of(shape).unwrap();
        for part in all_of::<Expander>(&pane) {
            part.set_is_expanded(true);
        }
        settle();
        let number = all_of::<NumericUpDown>(&pane).into_iter().find(|number| {
            number.is_effectively_visible()
                && ferroui_controls::automation::AutomationProperties::get_name(number).as_deref() == Some("Width")
                && number.get_visual_ancestors().filter_map(|visual| visual.cast::<Expander>()).any(|part| {
                    part.header().and_then(|header| header.downcast_ref::<String>().cloned()).as_deref() == Some("Size")
                })
        });
        let number = number.expect("the width");
        number.set_value(NumericUpDown::value_property(), number.value().map(|value| value + value));
        settle();
        let after = grid.size_of(shape).unwrap();
        assert!((after.width - before.width * 2.0).abs() < 2.0, "{before:?} {after:?}");
        assert!(all_of::<ToggleButton>(&pane).len() > 3);

        grid.select_drawings(&[chart]);
        settle();
        grid.select_chart_part(Some(SERIES));
        settle();
        let of_series = sections();
        assert!(!of_series.iter().any(|section| section == "Size"), "{of_series:?}");
        assert!(of_series != of_shape);
        grid.select_drawings(&[]);
        settle();
        assert_eq!(sections(), ["Format"]);
        assert!(stage.run(C::FormatObject) && !control.shows_format_pane());
        stage.close();
    });
}

#[test]
fn drawings_are_chosen_and_hidden_in_the_selection_pane() {
    run(|| {
        let (stage, chart, shape) = stage();
        let (control, grid) = (&stage.control, stage.control.grid());
        assert!(stage.run(C::SelectionPane) && control.shows_selection_pane());
        let pane = control.panes.selection.get().expect("the pane").clone();
        // The one in front is first.
        assert_eq!(pane.list().item_count(), 2);
        pane.list().set_selected_index(0);
        settle();
        assert_eq!(grid.selected_drawings(), [shape]);
        grid.select_drawings(&[chart]);
        settle();
        assert_eq!(pane.list().selected_index(), 1);
        stage.run(C::BringForward);
        assert_eq!(pane.list().selected_index(), 0);
        control.hide_drawings(Some(chart), true);
        settle();
        assert!(stage.drawing(chart).is_hidden && !stage.drawing(shape).is_hidden);
        control.hide_drawings(None, false);
        control.rename_drawing(chart, "Harvest");
        settle();
        assert_eq!((stage.drawing(chart).is_hidden, &*stage.drawing(chart).name), (false, "Harvest"));
        // Only one pane is beside the cells.
        control.set_shows_format_pane(true);
        settle();
        assert!(!control.shows_selection_pane());
        control.set_shows_format_pane(false);
        stage.close();
    });
}

#[test]
fn an_svg_picture_is_saved_with_a_bitmap_for_other_programs() {
    run(|| {
        let (stage, ..) = stage();
        let source = r#"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="100"><circle cx="50" cy="50" r="40"/></svg>"#;
        assert!(stage.control.grid().insert_picture(&source.as_bytes().into(), "", None));
        assert!(!stage.control.grid().insert_picture(&b"<svg".as_slice().into(), "", None));
        let file = stage.session.to_bytes(ferroui_spreadsheet_xlsx::FileFormat::Workbook).unwrap();
        let (workbook, _) = ferroui_spreadsheet_xlsx::read(file).unwrap();
        let picture = workbook.active().unwrap().drawings.last().unwrap().clone();
        assert_eq!(&*picture.name, "Picture 1");
        let object = object_of(&picture).expect("markup");
        let fill = object.content().child_local("blipFill").map(ferroui_drawingml::picture::PictureFill::read).unwrap();
        let data = |id: Option<&str>| match &object.part(id.unwrap()).unwrap().content {
            ferroui_spreadsheet_xlsx::PartContent::Data(data) => data.clone(),
            _ => panic!("no data"),
        };
        assert_eq!(&*data(fill.blip.svg()), source.as_bytes());
        let bitmap = ferroui_base::media::imaging::Bitmap::from_stream(&mut &*data(fill.blip.embed.as_deref())).unwrap();
        assert_eq!(bitmap.pixel_size(), ferroui_base::PixelSize::new(800, 400));
    });
}
