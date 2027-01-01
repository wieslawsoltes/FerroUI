//! Charts: inserting them, choosing for them, and their parts.

use super::{run, settle, stage, Stage};
use crate::flyouts::charts;
use crate::menus::Entry;
use crate::WordFlyout;
use ferroui_base::input::{MouseButton, RawInputModifiers};
use ferroui_base::{Point, Rect};
use ferroui_controls_office::chart_part_name;
use ferroui_openxml_charts::model::{LegendPosition, Series};
use ferroui_openxml_charts::{ChartKind, Part, Stacking};
use ferroui_platform_integration::headless::HeadlessWindowExtensions;
use ferroui_word_model::{docx, Document};

fn chart() -> Stage {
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
    /// Where a point of the selected chart is in the window.
    fn chart_point(&self, at: Point) -> Point {
        let canvas = self.editor.canvas();
        let object = canvas.selected_object().expect("a chart is selected");
        let at = canvas.from_chart(&object, at);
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

    fn press(&self, at: Point, to: Point) {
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
        // One step takes it away again.
        stage.keys("Ctrl+Z");
        assert!(!stage.session.has_chart());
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
