//! Charts: inserting them, choosing for them, and their parts.

use super::{run, settle, stage, Stage};
use crate::flyouts::charts;
use crate::look;
use crate::menus::Entry;
use crate::{WordCommand, WordFlyout, WordPane};
use ferroui_base::input::{MouseButton, RawInputModifiers};
use ferroui_base::{Point, Rect};
use ferroui_controls_office::chart_part_name;
use ferroui_drawingml::color::DrawingColor;
use ferroui_drawingml::fill::Fill;
use ferroui_openxml_charts::model::{LegendPosition, Series};
use ferroui_openxml_charts::{ChartKind, Part, Stacking};
use ferroui_platform_integration::headless::HeadlessWindowExtensions;
use ferroui_spreadsheet_core::{CellRef, CellValue, RangeRef};
use ferroui_word_model::edit::Selection;
use ferroui_word_model::{docx, Anchor, Document, Path, Position, StoryId};
use std::time::Duration;

pub(super) fn chart() -> Stage {
    let stage = stage();
    stage.write("Sales");
    stage.keys("Enter");
    let kinds = stage.editor.flyout_choices(WordFlyout::Chart);
    assert!(kinds.expect("kinds of charts").pick(0));
    settle();
    let _ = stage.window.capture_rendered_frame();
    stage
}

impl Stage {
    /// Lets the panes follow the last change, which they do when nobody types.
    pub(super) fn wait(&self) {
        std::thread::sleep(Duration::from_millis(250));
        settle();
    }

    /// Where a point of the selected chart is in the window.
    pub(super) fn chart_point(&self, at: Point) -> Point {
        let canvas = self.editor.canvas();
        let object = canvas.selected_object().expect("a chart is selected");
        let at = canvas.point_of_chart(&object, at);
        canvas
            .translate_point(at, &self.window)
            .expect("the canvas is shown")
    }

    fn place_of(&self, part: Part) -> Rect {
        let chart = self.session.selected_chart().expect("a chart is selected");
        let region = chart
            .drawing
            .regions(part)
            .next()
            .expect("the part is drawn");
        region.bounds().expect("the part has a place")
    }

    pub(super) fn press(&self, at: Point, to: Point) {
        let keys = RawInputModifiers::NONE;
        self.window.mouse_move(at, keys);
        self.window.mouse_down(at, MouseButton::Left, keys);
        if at != to {
            self.window.mouse_move(Point::new(at.x + 5.0, at.y), keys);
            self.window.mouse_move(to, keys);
        }
        self.window.mouse_up(to, MouseButton::Left, keys);
        settle();
        // The place of the parts is known when the page was drawn.
        let _ = self.window.capture_rendered_frame();
    }

    fn press_part(&self, part: Part) {
        let at = self.chart_point(self.place_of(part).center());
        self.press(at, at);
    }
}

const fn series(series: usize) -> Part {
    Part::Series { group: 0, series }
}

const fn point(series: usize, point: usize) -> Part {
    Part::Point {
        group: 0,
        series,
        point,
    }
}

#[test]
fn a_chart_is_inserted_with_its_data() {
    run(|| {
        let stage = chart();
        let data = docx::write_bytes(&stage.session.document(), Default::default()).unwrap();
        let document = docx::read_bytes(data).unwrap();
        let names = |document: &Document| {
            let session = crate::WordSession::new(document.clone());
            session.edit(|editor| {
                let start = editor
                    .document()
                    .start_of(ferroui_word_model::StoryId::BODY);
                let at = ferroui_word_model::Position::new(
                    start.story,
                    ferroui_word_model::Path::top(1),
                    0,
                );
                let end = at.with_offset(1);
                editor.select(ferroui_word_model::edit::Selection::new(at, end));
            });
            let chart = session.selected_chart().expect("the chart is saved");
            let names = chart.space.series().map(|(_, series)| series.name());
            (names.flatten().collect::<Vec<_>>(), {
                let at = session.read(|editor| editor.selected_object()).unwrap();
                session.read(|editor| editor.document().chart_workbook(&at).is_some())
            })
        };
        let (names, has_workbook) = names(&document);
        assert_eq!(names, ["Series 1", "Series 2", "Series 3"]);
        assert!(has_workbook);
        // One step takes it away again, once the keys are not for its cells.
        stage.editor.canvas().focus();
        stage.keys("Ctrl+Z");
        assert!(!stage.session.has_chart());
    });
}

#[test]
fn charts_of_office_2016_are_inserted_changed_and_saved() {
    run(|| {
        let stage = stage();
        let pick = |flyout: WordFlyout, kind: usize| {
            let choices = stage.editor.flyout_choices(flyout);
            assert!(choices.expect("there are choices").pick(kind));
            settle();
        };
        let saved = || {
            let data = docx::write_bytes(&stage.session.document(), Default::default()).unwrap();
            let session = crate::WordSession::new(docx::read_bytes(data).unwrap());
            session.edit(|editor| {
                let at = editor.document().start_of(StoryId::BODY);
                let end = at.with_offset(1);
                editor.select(Selection::new(at, end));
            });
            let chart = session.selected_chart().expect("the chart is saved");
            let is_drawn = |part: Part| chart.drawing.regions(part).next().is_some();
            (
                session.chart_kind(),
                is_drawn(series(0)) || is_drawn(point(0, 0)),
            )
        };
        for (index, kind) in ChartKind::EXTENDED.iter().enumerate() {
            let at = ChartKind::ALL.len() + index;
            pick(WordFlyout::Chart, at);
            assert_eq!(stage.session.chart_kind(), Some(*kind));
            assert_eq!(saved(), (Some(*kind), true), "{kind:?}");
            // Its cells are those of a sheet.
            let data = stage.session.chart_workbook().expect("the data of a chart");
            assert!(data.table.is_some(), "{kind:?}");
            for flyout in [
                WordFlyout::ChartStyles,
                WordFlyout::ChartLayouts,
                WordFlyout::ChartColors,
            ] {
                pick(flyout, 1);
                assert_eq!(stage.session.chart_kind(), Some(*kind), "{flyout:?}");
            }
            assert_eq!(saved(), (Some(*kind), true), "{kind:?}");
            // It becomes an older kind, and one of these again.
            pick(WordFlyout::ChartKinds, 0);
            let columns = ChartKind::Column(Stacking::None);
            assert_eq!(saved(), (Some(columns), true), "from {kind:?}");
            pick(WordFlyout::ChartKinds, at);
            assert_eq!(saved(), (Some(*kind), true), "again {kind:?}");
            stage.editor.canvas().focus();
            stage.keys("Delete");
            assert!(!stage.session.has_chart());
        }
    });
}

#[test]
fn clicks_and_keys_select_the_parts_of_a_chart() {
    run(|| {
        let stage = chart();
        assert_eq!(stage.session.chart_part(), None);
        stage.press_part(point(1, 2));
        assert_eq!(stage.session.chart_part(), Some(series(1)));
        // At another place, as it would be a double click else.
        let at = stage.chart_point(stage.place_of(point(1, 2)).center());
        let at = Point::new(at.x, at.y + 12.0);
        stage.press(at, at);
        assert_eq!(stage.session.chart_part(), Some(point(1, 2)));
        stage.keys("Right");
        assert_eq!(stage.session.chart_part(), Some(point(1, 3)));
        stage.keys("Up");
        assert_eq!(stage.session.chart_part(), Some(series(2)));
        // The first Escape leaves the part, the next one the chart.
        stage.keys("Escape");
        assert_eq!(stage.session.chart_part(), None);
        assert!(stage.session.has_chart());
        stage.press_part(Part::Title);
        assert_eq!(stage.session.chart_part(), Some(Part::Title));
        stage.keys("Delete");
        let chart = stage.session.selected_chart().expect("the chart is there");
        assert!(chart.space.chart.title.is_none());
        stage.keys("Ctrl+Z");
        let chart = stage.session.selected_chart().expect("the chart is there");
        assert!(chart.space.chart.title.is_some());
    });
}

#[test]
fn the_legend_of_a_chart_is_dragged() {
    run(|| {
        let stage = chart();
        stage.press_part(Part::Legend);
        assert_eq!(stage.session.chart_part(), Some(Part::Legend));
        let old = stage.place_of(Part::Legend);
        let from = stage.chart_point(old.center());
        let from = Point::new(from.x + 30.0, from.y);
        stage.press(from, Point::new(from.x + 60.0, from.y - 40.0));
        let new = stage.place_of(Part::Legend);
        assert!((new.x - old.x - 60.0).abs() < 2.0, "{old:?} {new:?}");
        assert!((new.y - old.y + 40.0).abs() < 2.0, "{old:?} {new:?}");
        assert_eq!(stage.session.chart_part(), Some(Part::Legend));
        // All of the way is one step.
        stage.keys("Ctrl+Z");
        let _ = stage.window.capture_rendered_frame();
        assert_eq!(stage.place_of(Part::Legend), old);
    });
}

#[test]
fn choices_change_the_selected_chart() {
    run(|| {
        let stage = chart();
        let space = || stage.session.selected_chart().expect("a chart");
        for flyout in [
            WordFlyout::ChartLayouts,
            WordFlyout::ChartStyles,
            WordFlyout::ChartColors,
            WordFlyout::ChartKinds,
        ] {
            let old = space();
            assert!(stage.editor.is_flyout_enabled(flyout));
            let choices = stage.editor.flyout_choices(flyout).expect("choices");
            assert!(choices.pick(choices.count() - 1), "{flyout:?}");
            assert_ne!(space().space, old.space, "{flyout:?}");
            stage.keys("Ctrl+Z");
            assert_eq!(space().space, old.space, "{flyout:?}");
        }
        // A series gets a kind of its own, and stays selected.
        stage.session.select_chart_part(Some(series(1)));
        let line = ChartKind::Line {
            stacking: Stacking::None,
            has_markers: false,
        };
        assert!(stage.session.set_chart_series_kind(1, line, true));
        let part = Part::Series {
            group: 1,
            series: 0,
        };
        assert_eq!(stage.session.chart_part(), Some(part));
        assert_eq!(stage.session.chart_series_kind(), Some((2, line, true)));
        assert_eq!(stage.session.chart_kind(), None);
        let chart = space();
        let name = |series: &Series| series.name();
        assert_eq!(
            name(&chart.space.chart.plot.groups[1].series[0]).as_deref(),
            Some("Series 2")
        );
        assert!(chart_part_name(&chart.space, part).contains("Series 2"));
    });
}

#[test]
fn the_menus_of_a_chart_have_its_elements_and_parts() {
    run(|| {
        let stage = chart();
        let names = |entries: &[Entry]| -> Vec<String> {
            let name = |entry: &Entry| match entry {
                Entry::Menu(name, _) => Some((*name).to_owned()),
                Entry::Other(name, ..) => Some(name.clone()),
                _ => None,
            };
            entries.iter().filter_map(name).collect()
        };
        let elements = charts::elements(&stage.session);
        assert!(names(&elements).contains(&"Legend".to_owned()));
        let legend = elements.into_iter().find_map(|entry| match entry {
            Entry::Menu("Legend", entries) => Some(entries),
            _ => None,
        });
        let right = legend.expect("the places of the legend").into_iter();
        let right = right.into_iter().find_map(|entry| match entry {
            Entry::Other(name, _, run) if name == "Right" => Some(run),
            _ => None,
        });
        right.expect("a place at the right")(&stage.editor);
        let chart = stage.session.selected_chart().expect("a chart");
        let position = chart
            .space
            .chart
            .legend
            .as_ref()
            .map(|legend| legend.position);
        assert_eq!(position, Some(LegendPosition::Right));
        let parts = names(&charts::parts(&stage.session));
        assert!(parts.contains(&"Chart Area".to_owned()), "{parts:?}");
        assert!(parts.contains(&"Plot Area".to_owned()), "{parts:?}");
        let menu = names(&stage.editor.text_menu());
        assert!(menu.contains(&"Chart Elements".to_owned()), "{menu:?}");
    });
}

#[test]
fn the_cells_of_a_chart_change_it_and_follow_it() {
    run(|| {
        let stage = chart();
        let values = || {
            let chart = stage.session.selected_chart().expect("a chart");
            let series = chart.space.series();
            series
                .map(|(_, series)| series.values.values.clone())
                .collect::<Vec<_>>()
        };
        let before = values();
        // A new chart comes with its cells.
        let cells = stage.editor.chart_data_editor().expect("the cells");
        assert!(cells.is_attached_to_visual_tree() && cells.bounds().height > 100.0);
        assert!(cells.is_keyboard_focus_within());
        let data = cells.session().expect("a workbook");
        let put = |row: u32, column: u32, text: &str| {
            let at = CellRef::new(row, column);
            data.select(&[RangeRef::new(at, at)], at);
            settle();
            stage.window.key_text_input(text);
            stage.keys("Enter");
        };
        put(1, 1, "12");
        assert_eq!(values()[0][0], Some(12.0));
        // A row below the others becomes a category, and a column beside them a series.
        let (rows, columns) = (before[0].len() as u32, before.len() as u32);
        put(rows + 1, 1, "7");
        assert_eq!(
            (values()[0].len(), values()[0].last()),
            (before[0].len() + 1, Some(&Some(7.0)))
        );
        put(1, columns + 1, "3");
        assert_eq!(values().len(), before.len() + 1);
        // The cells follow what is undone.
        while values() != before {
            assert!(stage.session.edit(|editor| editor.undo()));
        }
        stage.wait();
        let first = data.read_workbook(|workbook| {
            let sheet = workbook.sheet_at(0).expect("a sheet");
            sheet.cells.value(CellRef::new(1, 1))
        });
        assert_eq!(Some(first), before[0][0].map(CellValue::Number));
        stage.editor.run(WordCommand::SwitchRowColumn);
        assert_eq!(values().len(), before[0].len());
        // Without a chart there are no cells.
        stage.session.edit(|editor| {
            let start = editor.document().start_of(StoryId::BODY);
            editor.set_caret(start);
        });
        stage.wait();
        assert!(stage.editor.chart_data_editor().is_none());
        stage.editor.show_pane(WordPane::ChartData, false);
    });
}

#[test]
fn the_format_goes_to_the_selected_part() {
    run(|| {
        let stage = chart();
        stage.editor.show_pane(WordPane::Format, true);
        stage.wait();
        let red = Fill::Solid(DrawingColor::rgb(0xFF_0000));
        for part in [
            None,
            Some(Part::PlotArea),
            Some(series(1)),
            Some(point(0, 2)),
        ] {
            stage.session.select_chart_part(part);
            stage.wait();
            stage.session.edit(|editor| {
                assert!(look::set_fill(editor, &red), "{part:?}");
                assert!(look::change_line(editor, &|line| line.width = Some(38_100)));
            });
            let look = stage.session.read(look::look).expect("a look");
            let fill = look.fill.as_ref().map(|fill| &fill.value);
            let width = look.line.as_ref().and_then(|line| line.value.width);
            assert_eq!((fill, width), (Some(&red), Some(38_100)), "{part:?}");
        }
        let chart = stage.session.selected_chart().expect("a chart");
        let of_series = |index: usize| {
            let series = chart.space.series_at(0, index).expect("a series");
            series.properties.fill.clone()
        };
        assert_ne!(of_series(0), Some(red.clone()), "only one of its points");
        assert_eq!(of_series(1), Some(red));
        // A line has nothing to fill, and a chart no depth.
        for (flyout, is_enabled) in [
            (WordFlyout::ShapeFill, true),
            (WordFlyout::ShapeEffects, true),
            (WordFlyout::ShapeStyles, false),
        ] {
            assert_eq!(
                stage.editor.is_flyout_enabled(flyout),
                is_enabled,
                "{flyout:?}"
            );
        }
        let _ = stage.window.capture_rendered_frame();
    });
}

/// A picture of one red point.
pub(super) const POINT: &[u8] = &[
    0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 13, b'I', b'H', b'D', b'R', 0, 0, 0,
    1, 0, 0, 0, 1, 8, 2, 0, 0, 0, 0x90, 0x77, 0x53, 0xDE, 0, 0, 0, 12, b'I', b'D', b'A', b'T',
    0x78, 0x9C, 0x63, 0xF8, 0xCF, 0xC0, 0, 0, 3, 1, 1, 0, 0xC9, 0xFE, 0x92, 0xEF, 0, 0, 0, 0, b'I',
    b'E', b'N', b'D', 0xAE, 0x42, 0x60, 0x82,
];

#[test]
fn a_picture_fills_a_shape_and_a_part_of_a_chart() {
    run(|| {
        let stage = chart();
        stage.session.select_chart_part(Some(series(1)));
        assert!(stage.session.fill_with_picture(POINT.into()));
        assert!(!stage.session.fill_with_picture(b"no picture"[..].into()));
        stage.session.edit(|editor| {
            editor.set_caret(editor.document().start_of(StoryId::BODY));
            let size = (914_400, 914_400);
            assert!(editor.insert_shape("rect", size, &Anchor::default(), false));
        });
        assert!(stage.session.fill_with_picture(POINT.into()));
        let data = docx::write_bytes(&stage.session.document(), Default::default()).unwrap();
        let session = crate::WordSession::new(docx::read_bytes(data).unwrap());
        let mut filled = 0;
        for block in 0..2 {
            let start = Position::new(StoryId::BODY, Path::top(block), 0);
            session.edit(|editor| {
                editor.select(Selection::new(start.clone(), start.with_offset(1)));
            });
            session.select_chart_part(session.has_chart().then_some(series(1)));
            let look = session.read(look::look).expect("a shape or a chart");
            let Some(Fill::Picture(fill)) = look.fill.as_ref().map(|fill| fill.value.clone())
            else {
                panic!("no picture in {block}");
            };
            let name = fill.blip.embed.as_deref().expect("a part of the file");
            filled += usize::from(!name.is_empty());
        }
        assert_eq!(filled, 2);
    });
}
