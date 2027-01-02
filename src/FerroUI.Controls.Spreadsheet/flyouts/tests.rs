//! Tests of the flyouts: what they have for what is selected, and what a choice does.

use super::EditorFlyout as F;
use crate::commands::EditorCommand as C;
use crate::editor::menus::Entry;
use crate::editor::SpreadsheetEditor;
use crate::tests::{cell, range, run, session_with, settle, window_with, Stage, NONE};
use ferroui_base::{ObjectType, Ref, StaticType, Visual};
use ferroui_controls::MenuFlyout;
use ferroui_controls_office::{icon_names, ColorPalette, PaletteColor};
use ferroui_drawingml::color::{SchemeColor, SchemeSlot};
use ferroui_openxml_charts::ChartKind;
use ferroui_openxml_diagram::LayoutKind;
use ferroui_spreadsheet_core::drawing::{Sparkline, SparklineGroup};
use ferroui_spreadsheet_core::edit::SlicerTarget;
use ferroui_spreadsheet_core::pivot::{AxisField, PivotSource};
use ferroui_spreadsheet_core::style::{CellStyle, Color, Fill};
use ferroui_spreadsheet_core::Worksheet;
use std::rc::Rc;
use std::sync::Arc;

/// Two pixels beside each other.
const PICTURE: &[u8] = b"\
        \x89PNG\x0d\x0a\x1a\x0a\x00\x00\x00\x0dIHDR\x00\x00\x00\x02\x00\x00\x00\x01\x08\x06\x00\x00\x00\xf4\x22\
        \x7f\x8a\x00\x00\x00\x0eIDATx\xdac\xf8\xcf\xc0\xf0\x1f\x04\x01\x10\xf8\x03\xfdS\xfd\x8f\x19\x00\x00\x00\
        \x00IEND\xaeB`\x82";

fn first<T: ObjectType + StaticType>(root: &Ref<Visual>) -> Option<Ref<T>> {
    root.visual_children().to_vec().iter().find_map(|child| child.clone().cast::<T>().or_else(|| first(child)))
}

/// What the flyouts are about.
struct Editors {
    stage: Stage<SpreadsheetEditor>,
    shape: u32,
    picture: u32,
    chart: u32,
    diagram: u32,
    slicer: u32,
}

fn editors() -> Editors {
    let session = session_with(&[
        ("A1", "Fruit"),
        ("B1", "North"),
        ("C1", "South"),
        ("A2", "Plums"),
        ("B2", "8"),
        ("C2", "4"),
        ("A3", "Pears"),
        ("B3", "-3"),
        ("C3", "5"),
        ("A4", "Apples"),
        ("B4", "6"),
        ("C4", "1"),
    ]);
    let control = SpreadsheetEditor::new();
    control.set_session(Some(&session));
    let window = window_with(control.clone(), 1100.0, 800.0);
    let last = || session.read_sheet(|_, sheet| sheet.drawings.last().unwrap().id).unwrap();
    assert!(control.insert_shape("rect"));
    let shape = last();
    assert!(control.grid().insert_picture(&PICTURE.into(), "Picture", None));
    let picture = last();
    control.grid().select_drawings(&[]);
    assert!(control.insert_diagram(LayoutKind::OrganizationChart));
    let diagram = last();
    control.set_shows_diagram_pane(false);
    control.grid().select_drawings(&[]);
    session.select(&[range("A1:C4")], cell("A1"));
    assert!(control.insert_chart(ChartKind::ALL[0]));
    let chart = last();
    session.select(&[range("E2:E4")], cell("E2"));
    let group = SparklineGroup::default();
    let id = session.active_sheet();
    let done =
        session.edit("Sparklines", None, |workbook| workbook.set_sparklines(id, range("E2:E4"), (id, range("B2:C4")), group));
    assert!(done.is_some());
    let source = PivotSource::Range { sheet: "Sheet1".into(), range: range("A1:C4") };
    let environment = session.environment();
    let done = session.edit("Pivot table", None, |workbook| {
        let name = workbook.create_pivot(source, id, cell("N3"))?;
        workbook.change_pivot(id, &name, false, &environment, |table, cache| {
            table.add_to_axis(cache, AxisField::Field(0), true, 0);
            table.add_value(cache, 1, 0);
            Ok(())
        })
    });
    assert!(done.is_some());
    let name = session.read_sheet(|_, sheet| sheet.pivots[0].name.clone()).unwrap();
    assert!(control.insert_slicers(&[SlicerTarget::Pivot { sheet: id, name, field: 0 }]));
    let slicer = last();
    let editors = Editors { stage: Stage { window, control, session }, shape, picture, chart, diagram, slicer };
    editors.select(None);
    editors
}

impl Editors {
    fn select(&self, drawing: Option<u32>) {
        self.stage.session.select(&[range("B2:C4")], cell("B2"));
        self.stage.control.grid().select_drawings(drawing.as_slice());
        settle();
    }

    /// Selects what a flyout is about.
    fn select_for(&self, flyout: F) {
        use F as K;
        self.select(match flyout {
            K::ChartKinds | K::ChartElements | K::ChartLayouts | K::ChartColors | K::ChartStyles | K::ChartParts => {
                Some(self.chart)
            }
            K::PictureStyles | K::PictureCorrections | K::PictureColor | K::PictureTransparency => Some(self.picture),
            K::DiagramLayouts | K::DiagramStyles | K::DiagramColors | K::AddNode | K::DiagramBranch => Some(self.diagram),
            K::SlicerStyles => Some(self.slicer),
            K::ShapeStyles | K::ShapeFill | K::ShapeOutline | K::ShapeEffects | K::ChangeShape => Some(self.shape),
            _ => None,
        });
        if matches!(flyout, K::SparklineStyles | K::SparklineColor | K::SparklineMarkers | K::SparklineAxis) {
            self.stage.session.select(&[range("E2")], cell("E2"));
        }
        if matches!(flyout, K::DiagramBranch) {
            let grid = self.stage.control.grid();
            let node = grid.selected_diagram().unwrap().outline()[0].id.clone();
            grid.select_diagram_node(Some(&node));
        }
        if flyout.name().starts_with("Pivot") {
            self.stage.session.select(&[range("O4")], cell("O4"));
        }
    }

    fn sheet<R>(&self, read: impl FnOnce(&Worksheet) -> R) -> R {
        self.stage.session.read_sheet(|_, sheet| read(sheet)).unwrap()
    }

    fn style(&self, place: &str) -> Arc<CellStyle> {
        self.stage.session.read_sheet(|workbook, sheet| Arc::clone(workbook.styles.get(sheet.style(cell(place))))).unwrap()
    }

    fn undo_name(&self) -> Option<String> {
        self.stage.session.read(|document| document.undo_names().next().map(str::to_owned))
    }

    /// Takes a tile after it was seen in the cells, and takes the choice back.
    fn try_choice(&self, flyout: F, index: usize) {
        let choices = self.stage.control.flyout_choices(flyout).unwrap_or_else(|| panic!("{flyout:?} has nothing"));
        let before = self.sheet(Worksheet::clone);
        choices.preview(Some(index));
        settle();
        choices.preview(None);
        settle();
        assert!(self.sheet(|sheet| Arc::ptr_eq(&sheet.drawings, &before.drawings)), "{flyout:?} {index} left a preview");
        choices.pick(index);
        settle();
        // A table asks where its data is.
        if flyout == F::TableStyles && self.stage.control.has_dialog() {
            self.stage.control.accept_dialog();
            settle();
        }
        assert!(!self.stage.control.has_dialog(), "{flyout:?} {index} asks {:?}", self.stage.control.dialog_title());
    }
}

#[test]
fn names_and_icons_are_known() {
    for flyout in F::ALL {
        assert_eq!(F::from_name(flyout.name()), Some(*flyout));
        assert!(icon_names().any(|icon| icon == flyout.icon()), "{flyout:?} has no icon");
    }
    assert_eq!(F::from_name("Nothing"), None);
}

/// Every flyout has something for what it is about, as a button shows it.
#[test]
fn every_flyout_opens() {
    run(|| {
        let editors = editors();
        for flyout in F::ALL.iter().copied() {
            editors.select_for(flyout);
            let control = &editors.stage.control;
            if let Some(entries) = control.flyout_menu(flyout) {
                let may_be_empty = matches!(flyout, F::RecentFunctions | F::UseInFormula);
                assert!(!entries.is_empty() || may_be_empty, "{flyout:?} is empty");
                let menu = control.flyout(flyout).cast::<MenuFlyout>().expect("a menu");
                menu.show_at(&control.grid().clone().upcast());
                settle();
                assert_eq!(menu.items().count(), entries.len(), "{flyout:?}");
                menu.hide();
            } else {
                assert!(control.flyout_content(flyout, Rc::new(|| {})).is_some(), "{flyout:?} has nothing");
                let opened = control.flyout(flyout);
                opened.show_at(&control.grid().clone().upcast());
                settle();
                opened.hide();
            }
            settle();
        }
        editors.stage.close();
    });
}

/// Without a workbook there is nothing to choose, and nothing fails.
#[test]
fn flyouts_without_a_workbook_are_empty() {
    run(|| {
        let control = SpreadsheetEditor::new();
        let window = window_with(control.clone(), 400.0, 300.0);
        for flyout in F::ALL.iter().copied() {
            let _ = control.flyout_content(flyout, Rc::new(|| {}));
            let _ = control.flyout_commands(flyout);
            assert!(!control.apply_last_color(flyout), "{flyout:?}");
            assert!(control.last_color_shown(flyout).is_none(), "{flyout:?}");
        }
        window.close();
    });
}

/// Each choice of each gallery is one step that can be undone.
#[test]
fn every_choice_is_one_step() {
    run(|| {
        let editors = editors();
        let session = Rc::clone(&editors.stage.session);
        for flyout in F::ALL.iter().copied() {
            if matches!(flyout, F::Symbols) {
                continue;
            }
            editors.select_for(flyout);
            let Some(choices) = editors.stage.control.flyout_choices(flyout) else { continue };
            // The long galleries have more of the same kind.
            for index in (0..choices.count()).step_by((choices.count() / 12).max(1)) {
                editors.select_for(flyout);
                let steps = session.read(|document| document.undo_names().len());
                editors.try_choice(flyout, index);
                let now = session.read(|document| document.undo_names().len());
                assert!(now <= steps + 1, "{flyout:?} {index} makes {} steps", now - steps);
                if now > steps {
                    session.undo();
                    settle();
                }
            }
        }
        editors.stage.close();
    });
}

#[test]
fn cells_take_what_is_chosen() {
    run(|| {
        let editors = editors();
        let style = |editors: &Editors| editors.style("B2");
        // Percent, by its name.
        let choices = editors.stage.control.flyout_choices(F::NumberFormats).unwrap();
        let index =
            choices.groups().iter().flat_map(|group| group.tiles.iter()).position(|tile| tile.name.starts_with("Percent"));
        editors.try_choice(F::NumberFormats, index.expect("a format for percents"));
        assert_eq!(&*style(&editors).number_format, "0.00%");
        // Rules, and the look of cells.
        editors.try_choice(F::ConditionalFormats, 0);
        assert_eq!(editors.sheet(|sheet| sheet.conditional_formats.len()), 1);
        editors.try_choice(F::IconSets, 0);
        assert_eq!(editors.sheet(|sheet| sheet.conditional_formats.len()), 2);
        editors.select(None);
        editors.try_choice(F::CellStyles, 2);
        assert!(style(&editors).named > 0);
        editors.try_choice(F::TableStyles, 5);
        assert_eq!(editors.sheet(|sheet| sheet.tables.len()), 1);
        editors.stage.close();
    });
}

#[test]
fn the_last_color_is_kept() {
    run(|| {
        let editors = editors();
        let control = &editors.stage.control;
        assert_eq!(control.last_color(F::FillColor), PaletteColor::Rgb(0xFF_FF00));
        let content = control.flyout_content(F::FillColor, Rc::new(|| {})).unwrap();
        let window = window_with(content, 300.0, 400.0);
        let palette: Ref<ColorPalette> = first(&window.clone().upcast()).expect("a palette");
        let accent = PaletteColor::Theme(SchemeColor::Slot(SchemeSlot::Accent2), 0);
        palette.pick(accent);
        settle();
        window.close();
        let fill = |place: &str| editors.style(place).fill.clone();
        assert_eq!(fill("B2"), Fill::solid(Color::theme(5, 0.0)));
        assert_eq!(control.last_color(F::FillColor), accent);
        editors.stage.session.select(&[range("G7")], cell("G7"));
        assert!(control.apply_last_color(F::FillColor));
        settle();
        assert_eq!(fill("G7"), fill("B2"));
        assert!(control.last_color_shown(F::FillColor).is_some());
        editors.stage.close();
    });
}

#[test]
fn drawings_take_what_is_chosen() {
    run(|| {
        let editors = editors();
        let content = |id: u32| {
            editors.sheet(|sheet| {
                let drawing = sheet.drawings.iter().find(|drawing| drawing.id == id).expect("the drawing is there");
                format!("{:?}", drawing.content)
            })
        };
        for flyout in [F::ShapeStyles, F::ShapeEffects, F::ChartStyles, F::ChartColors, F::ChartLayouts, F::PictureStyles] {
            editors.select_for(flyout);
            let id = editors.stage.control.grid().selected_drawings()[0];
            let before = content(id);
            editors.try_choice(flyout, 3);
            assert!(content(id) != before, "{flyout:?} changes nothing");
        }
        editors.select(Some(editors.shape));
        let accent = PaletteColor::Theme(SchemeColor::Slot(SchemeSlot::Accent6), 0);
        editors.stage.control.remember_choice(F::ShapeFill, accent);
        assert!(editors.stage.control.apply_last_color(F::ShapeFill));
        assert!(content(editors.shape).contains("accent6"));
        assert!(editors.undo_name().is_some());
        editors.select(Some(editors.picture));
        assert!(editors.stage.control.reset_pictures());
        editors.stage.close();
    });
}

#[test]
fn sparklines_take_what_is_chosen() {
    run(|| {
        let editors = editors();
        editors.select_for(F::SparklineStyles);
        editors.try_choice(F::SparklineStyles, 1);
        let groups = |editors: &Editors| editors.sheet(|sheet| sheet.sparklines.to_vec());
        let all: Vec<Sparkline> = groups(&editors);
        assert!(all.iter().all(|sparkline| sparkline.group.color == Color::theme(5, -0.5)));
        let control = &editors.stage.control;
        for entry in control.flyout_menu(F::SparklineMarkers).unwrap() {
            if let Entry::Other(name, false, run) = entry {
                if name == "High Point" {
                    run(control);
                }
            }
        }
        settle();
        assert!(groups(&editors).iter().all(|sparkline| sparkline.group.show_high));
        editors.stage.close();
    });
}

/// A function of a menu asks for its arguments, and is at hand afterwards.
#[test]
fn functions_are_remembered() {
    run(|| {
        let editors = editors();
        let control = &editors.stage.control;
        assert!(control.last_functions().is_empty());
        editors.stage.session.select(&[range("G2")], cell("G2"));
        let help = ferroui_spreadsheet_core::calc::help_of("PMT").expect("a function");
        control.ask_function(help);
        settle();
        assert!(control.has_dialog());
        control.accept_dialog();
        settle();
        assert_eq!(control.last_functions(), ["PMT"]);
        control.grid().cancel_edit();
        editors.stage.close();
    });
}

/// The pointer draws a shape where it is dragged.
#[test]
fn a_shape_is_drawn_with_the_pointer() {
    run(|| {
        let editors = editors();
        editors.select(None);
        let count = editors.sheet(|sheet| sheet.drawings.len());
        assert!(editors.stage.control.draw_shape("ellipse"));
        assert!(editors.stage.control.grid().is_placing());
        let at = |place: &str| {
            let center = editors.stage.control.grid().place_of(range(place)).unwrap().center();
            editors.stage.control.grid().translate_point(center, &editors.stage.window).unwrap()
        };
        editors.stage.drag(at("J8"), at("K14"), NONE);
        settle();
        assert!(!editors.stage.control.grid().is_placing());
        assert_eq!(editors.sheet(|sheet| sheet.drawings.len()), count + 1);
        assert!(editors.stage.control.execute(C::Undo));
        assert_eq!(editors.sheet(|sheet| sheet.drawings.len()), count);
        editors.stage.close();
    });
}
