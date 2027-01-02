//! Tests of the whole editor: its commands, panes, menus and questions.

use super::menus::Entry;
use super::{EditorPane, EditorStatus, EditorView, FormatSection, PresentationEditor, Protection};
use crate::canvas::EditorTool;
use crate::commands::EditorCommand as C;
use crate::film::{FilmExport, FilmFormat};
use crate::objects::{ObjectEditor, ObjectPicture};
use crate::slide_list::ListTarget;
use crate::tests::{all, run, session, settle, window_with, Stage, CONTROL, NONE, PICTURE, SHIFT};
use ferroui_base::input::{InputElement, Key, RawInputModifiers};
use ferroui_base::interactivity::RoutedEventArgs;
use ferroui_base::platform::{register_spell_checker, ISpellChecker, SpellCheckCompletion, SpellingError};
use ferroui_base::threading::{Dispatcher, DispatcherPriority};
use ferroui_base::{Point, Ref, Visual};
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::{
    Button, CheckBox, ComboBox, Control, Expander, ListBox, NumericUpDown, ProgressBar, TextBlock, TextBox,
};
use ferroui_controls_office::DiagramOutline;
use ferroui_controls_office::{ColorButton, PaletteColor, TileView};
use ferroui_controls_spreadsheet::SpreadsheetEditor;
use ferroui_drawingml::color::DrawingColor;
use ferroui_drawingml::fill::{Fill, GradientFill};
use ferroui_drawingml::geometry::PresetShape;
use ferroui_drawingml::properties::Geometry;
use ferroui_drawingml::table::BuiltInStyle;
use ferroui_drawingml::text::{
    Bullet, BulletSize, TabAlignment, TextBody, TextCaps, TextSpacing, UnderlineFill, UnderlineKind,
};
use ferroui_drawingml::transform::{EmuRect, Transform2D};
use ferroui_openxml::units::{emu_to_pixels, pixels_to_emu, EMU_PER_INCH};
use ferroui_openxml_charts::model::{AxisKind, Crossing, MarkerSymbol, TickLabels, TickMark};
use ferroui_openxml_charts::{ChartKind, ChartSpace, Defaults, Part, Stacking};
use ferroui_openxml_diagram::LayoutKind;
use ferroui_platform_integration::headless::HeadlessWindowExtensions;
use ferroui_presentation::edit::{FooterDate, Selection, TextPlace, TextSelection};
use ferroui_presentation::model::{ObjectFile, PlaceholderKind, Presentation, Shape, SheetRef};
use ferroui_presentation::render::SheetColors;
use ferroui_presentation::show::{LinkAction, ShowKind, ShowSettings};
use ferroui_presentation::timing::{Preset, Target, Trigger};
use ferroui_spreadsheet_core::{CellRef, CellValue, RangeRef};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

fn stage() -> Stage<PresentationEditor> {
    let (session, control) = (session(), PresentationEditor::new());
    control.set_session(Some(&session));
    let window = window_with(control.clone(), 1200.0, 800.0);
    Stage { window, control, session }
}

/// The middle of something in its own coordinates.
fn middle(visual: &Visual) -> Point {
    Point::new(visual.bounds().width / 2.0, visual.bounds().height / 2.0)
}

impl Stage<PresentationEditor> {
    fn add(&self, text: &str) -> u32 {
        let emu = pixels_to_emu;
        let shape = PresetShape::from_name("rect").unwrap();
        let mut drawn =
            Shape::drawn(Geometry::preset(shape), EmuRect::new(emu(100.0), emu(100.0), emu(300.0), emu(200.0)));
        if !text.is_empty() {
            *drawn.text_mut() = TextBody::new(text);
        }
        let id = self.session.edit(|editor| editor.insert_shape("Insert Shape", drawn, "Rectangle"));
        settle();
        id.unwrap()
    }

    fn select(&self, shapes: &[u32]) {
        self.session.edit(|editor| editor.select(Selection::shapes(shapes.to_vec())));
        settle();
    }

    #[track_caller]
    fn execute(&self, command: C) {
        assert!(self.control.execute(command), "{command:?} did nothing");
        settle();
    }

    /// The button with a text.
    fn press(&self, text: &str) {
        let buttons = self.all::<Button>();
        let is_it = |button: &&Ref<Button>| {
            button.is_effectively_visible()
                && button
                    .content()
                    .is_some_and(|content| content.as_any().downcast_ref::<String>().is_some_and(|own| own == text))
        };
        let button = buttons.iter().find(is_it).unwrap_or_else(|| panic!("there is no button {text}"));
        button.bring_into_view();
        settle();
        let at = button.translate_point(middle(button), &self.window).unwrap();
        self.click_window(at, NONE);
    }

    fn slide_count(&self) -> usize {
        self.session.read(|editor| editor.document().slide_count())
    }
}

#[test]
fn every_command_can_be_asked_for() {
    run(|| {
        let stage = stage();
        for shapes in [vec![], vec![stage.add("One"), stage.add("")]] {
            stage.select(&shapes);
            let status = stage.control.status().unwrap();
            for command in C::ALL {
                let _ = (status.is_enabled(*command), status.is_checked(*command), EditorStatus::is_toggle(*command));
                assert!(!command.label().is_empty());
            }
            assert!(status.is_enabled(C::NewSlide) && !status.is_enabled(C::Redo) && !status.is_enabled(C::Crop));
            assert_eq!(status.is_enabled(C::Group), !shapes.is_empty());
        }
        stage.control.set_is_read_only(true);
        let status = stage.control.status().unwrap();
        assert!(!status.is_enabled(C::NewSlide) && !status.is_enabled(C::Bold) && !status.is_enabled(C::NextSlide));
        assert!(status.is_enabled(C::Find) && status.is_enabled(C::ShowFromStart));
        assert!(!stage.control.execute(C::NewSlide));
        stage.close();
    });
}

/// Runs everything that does not wait for a file, on a slide with one of each kind of shape.
#[test]
fn commands_run_on_every_kind_of_shape() {
    run(|| {
        let stage = stage();
        let text = stage.add("Some words in a shape");
        let (picture, table) = stage.session.edit(|editor| {
            let picture = editor.insert_picture(&Arc::from(PICTURE), "two", None).unwrap();
            (picture, editor.insert_table(3, 3, None, BuiltInStyle::DEFAULT).unwrap())
        });
        let files = [
            C::NewPresentation,
            C::Open,
            C::Save,
            C::SaveAs,
            C::ExportPdf,
            C::ExportPictures,
            C::ExportGif,
            C::SaveTheme,
            C::ExportVideo,
            C::ExportSvg,
            C::ExportOutline,
            C::SlidesFromOutline,
            C::InsertObject,
            C::SaveObject,
            C::ReplaceObject,
            C::ExportSelection,
            C::Print,
            C::InsertPicture,
            C::PhotoAlbum,
            C::InsertVideo,
            C::InsertAudio,
            C::ChangePicture,
            C::OpenLink,
            C::ShowFromStart,
            C::ShowFromCurrent,
            C::PresenterView,
            C::ReadingView,
            C::PreviewTransition,
            C::PreviewAnimations,
        ];
        for shape in [text, picture, table] {
            for command in C::ALL.iter().filter(|command| !files.contains(command)) {
                let before = stage.session.document();
                stage.select(&[shape]);
                stage.control.execute(*command);
                settle();
                stage.control.close_dialog();
                stage.control.set_view(EditorView::Normal);
                stage.control.slide_editor().canvas().set_tool(Default::default());
                // Everything is there again for the next one.
                stage.session.open(before, None);
                settle();
            }
        }
        stage.close();
    });
}

#[test]
fn the_keys_of_commands_work_where_they_belong() {
    run(|| {
        let stage = stage();
        let id = stage.add("Word");
        stage.control.slide_editor().canvas().focus();
        stage.select(&[id]);
        stage.key(Key::B, CONTROL);
        let bold = |stage: &Stage<PresentationEditor>| stage.control.status().unwrap().is_checked(C::Bold);
        assert!(bold(&stage));
        stage.key(Key::M, CONTROL);
        assert_eq!(stage.slide_count(), 2);
        // In the notes the keys for characters are not for the slide.
        stage.session.edit(|editor| editor.select_slides(&[0], 0));
        stage.select(&[id]);
        stage.control.notes_box().focus();
        stage.key(Key::B, CONTROL);
        assert!(bold(&stage));
        stage.key(Key::F9, SHIFT);
        assert!(stage.session.view_options().shows_grid);
        stage.close();
    });
}

#[test]
fn notes_are_typed_and_undone() {
    run(|| {
        let stage = stage();
        let notes = stage.control.notes_box().clone();
        notes.focus();
        stage.window.key_text_input("Say hello");
        settle();
        assert_eq!(stage.session.read(|editor| editor.notes_text(0)), "Say hello");
        stage.execute(C::NewSlide);
        assert_eq!(notes.text().unwrap_or_default(), "");
        stage.execute(C::PreviousSlide);
        assert_eq!(notes.text().unwrap_or_default(), "Say hello");
        stage.execute(C::Undo);
        stage.execute(C::Undo);
        assert_eq!(notes.text().unwrap_or_default(), "");
        stage.close();
    });
}

#[test]
fn views_show_their_parts() {
    run(|| {
        let stage = stage();
        let control = &stage.control;
        let is_seen = |visual: &Visual| visual.is_attached_to_visual_tree() && visual.bounds().width > 1.0;
        assert!(is_seen(control.slide_list()) && is_seen(control.slide_editor()) && !is_seen(control.slide_sorter()));
        stage.execute(C::SorterView);
        assert!(!is_seen(control.slide_list()) && !is_seen(control.slide_editor()) && is_seen(control.slide_sorter()));
        stage.execute(C::MasterView);
        assert!(is_seen(control.slide_editor()) && control.status().unwrap().is_master());
        stage.execute(C::CloseMaster);
        assert_eq!(stage.session.read(|editor| editor.view()), SheetRef::Slide(0));
        stage.execute(C::Notes);
        assert!(!control.notes_box().is_effectively_visible());
        for (command, pane) in [
            (C::FormatPane, EditorPane::Format),
            (C::AnimationPane, EditorPane::Animation),
            (C::SelectionPane, EditorPane::Selection),
            (C::ReuseSlides, EditorPane::Reuse),
            (C::CheckAccessibility, EditorPane::Accessibility),
            (C::Compare, EditorPane::Compare),
            (C::CommentsPane, EditorPane::Comments),
        ] {
            stage.execute(command);
            assert_eq!(control.pane(), Some(pane));
            assert!(control.status().unwrap().is_checked(command));
        }
        stage.execute(C::CommentsPane);
        assert_eq!(control.pane(), None);
        stage.close();
    });
}

#[test]
fn a_layout_is_made_with_the_commands() {
    run(|| {
        let stage = stage();
        let status = || stage.control.status().unwrap();
        assert!(!status().is_enabled(C::InsertLayout) && !status().is_enabled(C::LayoutFooters));
        stage.execute(C::MasterView);
        stage.execute(C::InsertLayout);
        assert!(status().is_checked(C::LayoutTitle) && status().is_checked(C::LayoutFooters));
        stage.execute(C::LayoutFooters);
        assert!(!status().is_checked(C::LayoutFooters) && !status().is_enabled(C::LayoutText));
        let canvas = stage.control.canvas();
        let tool = EditorTool::Placeholder { kind: PlaceholderKind::Picture, is_vertical: false };
        canvas.set_tool(tool.clone());
        assert_eq!(status().tool, tool);
        canvas.finish_shape(Point::new(100.0, 200.0), Point::new(400.0, 500.0));
        assert_eq!(canvas.tool(), EditorTool::Select);
        let kinds = stage.session.read(|editor| {
            let sheet = editor.sheet();
            let kinds = sheet.shapes.iter().filter_map(|shape| shape.placeholder.as_ref());
            kinds.map(|place| place.kind).collect::<Vec<_>>()
        });
        assert_eq!(kinds, [PlaceholderKind::Title, PlaceholderKind::Picture]);

        stage.execute(C::RenameLayout);
        let input =
            stage.all::<TextBox>().into_iter().rfind(|input| input.text().as_deref() == Some("Custom Layout")).unwrap();
        input.set_text(Some("Photo"));
        stage.press("OK");
        assert_eq!(stage.session.read(|editor| editor.layout_name()).as_deref(), Some("Photo"));
        assert!(status().is_enabled(C::DeleteLayout));
        stage.execute(C::DeleteLayout);

        stage.execute(C::InsertMaster);
        assert!(status().is_checked(C::PreserveMaster) && status().is_checked(C::LayoutText));
        stage.execute(C::DeleteLayout);
        assert!(!status().is_enabled(C::DeleteLayout), "the only master stays");
        stage.execute(C::CloseMaster);
        assert_eq!(stage.slide_count(), 1);
        stage.close();
    });
}

#[test]
fn slides_of_another_presentation_are_taken() {
    run(|| {
        let stage = stage();
        stage.execute(C::ReuseSlides);
        let button = |name: &str| {
            let is_it = |button: &Ref<Button>| {
                button.content().is_some_and(|text| text.as_any().downcast_ref::<String>().is_some_and(|it| it == name))
            };
            stage.all::<Button>().into_iter().find(is_it).filter(|button| button.is_effectively_visible())
        };
        assert!(button("Browse…").is_some() && button("Insert").is_none());
        let mut other = Presentation::new();
        for _ in 0..30 {
            other.insert_slide(1, 0, 1);
        }
        let count = other.slide_count();
        stage.control.reuse_slides("Other.pptx", other);
        settle();
        let insert = button("Insert").unwrap();
        assert!(!insert.is_enabled());
        let list = stage.all::<ListBox>().into_iter().find(|list| list.item_count() == count as i32);
        let list = list.expect("the list of the slides");
        // Only the slides that are seen have a picture.
        let rows = stage.all::<TileView>().len();
        assert!(rows > 2 && rows < count, "{rows}");
        list.selection().select(1);
        list.selection().select(3);
        assert!(insert.is_enabled());
        let before = stage.session.read(|editor| editor.document().slide_count());
        let press = |button: &Ref<Button>| {
            button.raise_event(&RoutedEventArgs::with_event(Button::click_event()));
        };
        press(&insert);
        assert_eq!(stage.session.read(|editor| editor.document().slide_count()), before + 2);
        press(&button("Insert All").unwrap());
        assert_eq!(stage.session.read(|editor| editor.document().slide_count()), before + 2 + count);
        press(&button("Use Design").unwrap());
        stage.close();
    });
}

#[test]
fn the_data_of_a_chart_are_edited_under_the_slide() {
    run(|| {
        let stage = stage();
        let chart = stage.session.edit(|editor| editor.insert_chart(ChartKind::Column(Stacking::None))).unwrap();
        settle();
        let values = || {
            stage.session.read(|editor| {
                let space = ChartSpace::read(&editor.chart_markup(chart).unwrap(), Defaults::Later).unwrap();
                space.series().map(|(_, series)| series.values.values.clone()).collect::<Vec<_>>()
            })
        };
        let before = values();
        stage.execute(C::EditChartData);
        assert!(stage.control.status().unwrap().is_checked(C::EditChartData));
        assert!(!stage.control.notes_box().is_effectively_visible());
        let cells = stage.control.chart_data_editor().unwrap();
        assert!(cells.is_attached_to_visual_tree() && cells.bounds().height > 100.0);
        assert!(cells.is_keyboard_focus_within());
        let data = cells.session().unwrap();
        // A value that is typed is seen in the chart.
        let at = CellRef::new(1, 1);
        let put = |row: u32, column: u32, text: &str| {
            let at = CellRef::new(row, column);
            data.select(&[RangeRef::new(at, at)], at);
            settle();
            stage.window.key_text_input(text);
            stage.key(Key::Enter, NONE);
        };
        put(1, 1, "12");
        assert_eq!(values()[0][0], Some(12.0));
        // A row below the others becomes a category, and a column beside them a series.
        let (rows, columns) = (before[0].len() as u32, before.len() as u32);
        put(rows + 1, 1, "7");
        assert_eq!((values()[0].len(), values()[0].last()), (before[0].len() + 1, Some(&Some(7.0))));
        put(1, columns + 1, "3");
        assert_eq!(values().len(), before.len() + 1);
        // Undo takes back all that was typed, and the cells follow it.
        stage.execute(C::Undo);
        assert_eq!(values(), before);
        assert!(stage.control.chart_data_editor().is_some());
        let value = data.read_workbook(|workbook| workbook.sheet_at(0).unwrap().cells.value(at));
        assert_eq!(value, CellValue::Number(before[0][0].unwrap()));
        stage.execute(C::SwitchRowColumn);
        assert_eq!(values().len(), before[0].len());
        // The cells go with the chart.
        stage.session.edit(|editor| editor.new_slide(None));
        settle();
        assert!(stage.control.chart_data_editor().is_none());
        assert!(stage.control.notes_box().is_effectively_visible());
        stage.close();
    });
}

#[test]
fn the_outline_is_edited() {
    run(|| {
        let stage = stage();
        stage.session.edit(|editor| editor.set_layout(0, 1));
        stage.execute(C::OutlineView);
        let outline = stage.control.outline_view().clone();
        let inputs = outline.inputs(0);
        assert_eq!(inputs.len(), 2);
        inputs[0].focus();
        stage.window.key_text_input("Plan");
        stage.key(Key::Enter, CONTROL);
        assert!(inputs[1].is_focused());
        stage.window.key_text_input("First");
        stage.key(Key::Enter, NONE);
        stage.key(Key::Tab, NONE);
        stage.window.key_text_input("Detail");
        settle();
        let texts = stage.session.read(|editor| editor.outline(0));
        assert_eq!(texts.iter().map(|text| &*text.text).collect::<Vec<_>>(), ["Plan", "First\n\tDetail"]);
        stage.key(Key::Tab, SHIFT);
        assert_eq!(stage.session.read(|editor| editor.outline(0))[1].text, "First\nDetail");
        // Enter in a title makes the next slide, which has the focus then.
        inputs[0].focus();
        stage.key(Key::Enter, NONE);
        assert_eq!(stage.slide_count(), 2);
        assert!(outline.inputs(1)[0].is_focused());
        assert_eq!(stage.session.read(|editor| editor.slide()), Some(1));
        stage.close();
    });
}

#[test]
fn text_is_found_and_replaced() {
    run(|| {
        let stage = stage();
        let id = stage.add("one two one");
        stage.control.slide_editor().canvas().focus();
        stage.key(Key::H, CONTROL);
        let bar = stage.control.search_bar().clone();
        assert!(bar.is_visible() && bar.text_box().is_focused());
        bar.text_box().set_text(Some("one"));
        stage.key(Key::Enter, NONE);
        let range = stage.session.read(|editor| editor.edited_text().map(|(_, selection, _)| selection.to_range()));
        assert!(range.is_some_and(|range| !range.is_empty()));
        bar.replacement_box().set_text(Some("three"));
        bar.replace(true);
        let text = stage.session.read(|editor| editor.sheet().shape(id).unwrap().text.as_ref().unwrap().text());
        assert_eq!(text, "three two three");
        stage.key(Key::Escape, NONE);
        assert!(!bar.is_visible());
        stage.close();
    });
}

#[test]
fn the_format_pane_reads_and_writes() {
    run(|| {
        let stage = stage();
        let id = stage.add("Text");
        stage.select(&[id]);
        stage.execute(C::FormatPane);
        stage.all::<Expander>().iter().for_each(|section| section.set_is_expanded(true));
        settle();
        let number = |name: &str| {
            let label = stage.all::<TextBlock>();
            let label =
                label.iter().find(|label| label.text().as_deref() == Some(name) && label.is_effectively_visible());
            let row = label.unwrap_or_else(|| panic!("no {name}")).visual_parent().unwrap();
            let mut found = Vec::new();
            all::<NumericUpDown>(&row, &mut found);
            found.remove(0)
        };
        let value = |name: &str| number(name).value().map(|value| value.to_f64());
        assert_eq!(value("Height"), Some(2.08));
        number("Height").set_numeric_value(Some(ferroui_base::utilities::Decimal::from_f64(3.0)));
        settle();
        let height = || stage.session.read(|editor| editor.laid().shape(id).unwrap().transform.bounds.height);
        assert_eq!(height(), 3 * EMU_PER_INCH);
        // What is changed elsewhere is shown.
        stage.execute(C::Undo);
        assert_eq!(value("Height"), Some(2.08));
        let can_undo = stage.session.read(|editor| editor.redo_name().is_some());
        assert!(can_undo, "showing a value changed something");

        // A color under the pointer is seen on the slide, and gone with the pointer.
        let palette = stage.all::<ColorButton>().into_iter().find(|button| button.is_effectively_visible()).unwrap();
        let fill = || {
            stage.session.read(|editor| editor.laid().shape(id).unwrap().appearance.fill.clone().map(|fill| fill.value))
        };
        let before = fill();
        let red = PaletteColor::of_color(ferroui_base::media::Color::from_rgb(255, 0, 0));
        palette.palette().preview(Some(red));
        assert!(matches!(fill(), Some(Fill::Solid(color)) if Some(&color) == red.to_drawing().as_ref()));
        palette.palette().preview(None);
        assert_eq!(fill(), before);
        palette.palette().pick(red);
        assert_ne!(fill(), before);
        stage.execute(C::Undo);
        assert_eq!(fill(), before);

        // Every other kind of fill.
        let kinds = stage.all::<ComboBox>();
        for kind in [0, 2, 3, 1] {
            kinds[0].set_selected_index(kind);
            settle();
            assert_eq!(kinds[0].selected_index(), kind);
        }
        // Nothing is selected: the background.
        stage.select(&[]);
        let shown: Vec<_> = stage.all::<Expander>().into_iter().filter(|section| section.is_visible()).collect();
        assert_eq!(shown.len(), 1);
        stage.close();
    });
}

#[test]
fn the_format_pane_has_fonts_bullets_and_paragraphs() {
    run(|| {
        let stage = stage();
        let id = stage.add("First\nSecond");
        stage.select(&[id]);
        stage.execute(C::Numbering);
        stage.execute(C::FormatPane);
        stage.all::<Expander>().iter().for_each(|section| section.set_is_expanded(true));
        settle();
        let row = |name: &str| {
            let labels = stage.all::<TextBlock>();
            let label =
                labels.iter().find(|label| label.text().as_deref() == Some(name) && label.is_effectively_visible());
            label.unwrap_or_else(|| panic!("no {name}")).visual_parent().unwrap()
        };
        let number = |name: &str, value: f64| {
            let mut found = Vec::new();
            all::<NumericUpDown>(&row(name), &mut found);
            found[0].set_numeric_value(Some(ferroui_base::utilities::Decimal::from_f64(value)));
            settle();
        };
        let choose = |name: &str, index: i32| {
            let mut found = Vec::new();
            all::<ComboBox>(&row(name), &mut found);
            found[0].set_selected_index(index);
            settle();
        };
        let format = || stage.session.read(|editor| editor.text_format());

        number("Start at", 5.0);
        number("Bullet size", 80.0);
        let paragraph = format().paragraph;
        assert!(matches!(paragraph.bullet, Some(Bullet::Auto { start: Some(5), .. })), "{:?}", paragraph.bullet);
        assert_eq!(paragraph.bullet_size, Some(BulletSize::Percent(80_000)));

        choose("Underline", 3);
        choose("Capitals", 1);
        number("Raised by", 30.0);
        let characters = format().characters;
        assert_eq!(characters.underline, Some(UnderlineKind::Double));
        assert_eq!((characters.caps, characters.baseline), (Some(TextCaps::Small), Some(30_000)));
        let mut color = Vec::new();
        all::<ColorButton>(&row("Underline color"), &mut color);
        color[0].palette().pick(PaletteColor::of_color(ferroui_base::media::Color::from_rgb(255, 0, 0)));
        assert!(matches!(format().characters.underline_fill, Some(UnderlineFill::Own(Fill::Solid(_)))));

        number("Before text", 1.0);
        choose("Special", 1);
        number("By", 0.25);
        number("Spacing before", 12.0);
        choose("Line spacing", 3);
        number("Height of a line", 30.0);
        let paragraph = format().paragraph;
        assert_eq!((paragraph.margin_start, paragraph.indent), (Some(EMU_PER_INCH), Some(EMU_PER_INCH / 4)));
        assert_eq!(paragraph.space_before, Some(TextSpacing::Points(1_200)));
        assert_eq!(paragraph.line_spacing, Some(TextSpacing::Points(3_000)));

        stage.press("Add Tab Stop");
        stage.press("Add Tab Stop");
        number("Tab stop 1", 2.5);
        let tabs = || format().paragraph.tabs.map(|tabs| tabs.to_vec()).unwrap_or_default();
        let places: Vec<_> = tabs().iter().map(|tab| tab.position).collect();
        // They stay in their order.
        assert_eq!(places, [2 * EMU_PER_INCH, 5 * EMU_PER_INCH / 2]);
        choose("Text at it", 2);
        assert_eq!(tabs()[0].alignment, TabAlignment::Right);
        choose("Text at it", 4);
        assert_eq!(tabs().len(), 1);

        // All of it is one step each, and can be undone.
        while stage.session.read(|editor| editor.undo_name().is_some()) {
            stage.execute(C::Undo);
        }
        stage.close();
    });
}

#[test]
fn a_part_of_the_format_pane_is_opened() {
    run(|| {
        let stage = stage();
        let id = stage.add("Text");
        let open = |stage: &Stage<PresentationEditor>| -> Vec<String> {
            let sections = stage.all::<Expander>().into_iter().filter(|part| part.is_visible() && part.is_expanded());
            let title = |part: Ref<Expander>| part.header()?.as_any().downcast_ref::<String>().cloned();
            sections.filter_map(title).collect()
        };
        stage.select(&[]);
        assert!(!stage.control.status().unwrap().is_enabled(C::AltText), "nothing is selected");
        stage.select(&[id]);
        for (command, section) in [
            (C::FontOptions, FormatSection::Font),
            (C::ParagraphOptions, FormatSection::Paragraph),
            (C::SizeOptions, FormatSection::Size),
            (C::AltText, FormatSection::AltText),
        ] {
            stage.execute(command);
            settle();
            assert_eq!(stage.control.pane(), Some(EditorPane::Format));
            assert_eq!(open(&stage), [section.title()]);
        }
        use FormatSection as Part;
        for section in [Part::Fill, Part::Line, Part::TextFill, Part::Shadow, Part::Rotation, Part::TextBox] {
            assert!(stage.control.show_format(section), "{section:?}");
        }
        // There are no bullets, and no picture.
        assert!(!stage.control.status().unwrap().is_enabled(C::BulletOptions));
        assert!(!stage.control.show_format(Part::Bullets));
        assert!(!stage.control.show_format(Part::Picture));
        stage.execute(C::Bullets);
        stage.execute(C::BulletOptions);
        assert_eq!(open(&stage), [Part::Bullets.title()]);
        stage.select(&[]);
        assert!(stage.control.show_format(Part::Background));
        stage.close();
    });
}

#[test]
fn animations_are_listed_and_changed() {
    run(|| {
        let stage = stage();
        let (one, two) = (stage.add("One"), stage.add("Two"));
        stage.session.edit(|editor| {
            editor.change_timing("Add Animation", |timing| {
                for shape in [one, two] {
                    timing.effects.push(Preset::all()[1].build(&Target::Shape(shape), None, Trigger::Click));
                }
            })
        });
        stage.select(&[two]);
        stage.execute(C::AnimationPane);
        let list = stage.all::<ListBox>().into_iter().find(|list| list.items().count() == 2).expect("the list");
        assert_eq!(list.selected_index(), 1);
        list.set_selected_index(0);
        settle();
        assert_eq!(stage.session.read(|editor| editor.selection().shapes.clone()), [one]);
        stage.press("▼");
        let order = |stage: &Stage<PresentationEditor>| -> Vec<u32> {
            stage
                .session
                .read(|editor| editor.timing().effects.iter().filter_map(|effect| effect.target.shape()).collect())
        };
        assert_eq!(order(&stage), [two, one]);
        let start = stage.all::<ComboBox>().into_iter().find(|choice| choice.items().count() == 3).expect("the start");
        start.set_selected_index(2);
        settle();
        let trigger = stage.session.read(|editor| editor.timing().effects[1].trigger);
        assert_eq!(trigger, Trigger::After);
        // Something that only appears has no way on which it can bounce.
        let bounce = || {
            let is_it = |number: &Ref<NumericUpDown>| {
                AutomationProperties::get_name(number).as_deref() == Some("Bounce End")
                    && number.is_effectively_visible()
            };
            stage.all::<NumericUpDown>().into_iter().find(is_it)
        };
        assert!(bounce().is_none());
        stage.session.edit(|editor| {
            let fly = Preset::all().iter().find(|preset| preset.name == "Fly In").unwrap();
            editor.change_timing("Change", |timing| {
                timing.effects[1] = fly.build(&Target::Shape(one), None, Trigger::Click);
            })
        });
        settle();
        let number = bounce().expect("the bounce");
        number.set_numeric_value(Some(ferroui_base::utilities::Decimal::from_f64(0.2)));
        settle();
        let effect = stage.session.read(|editor| editor.timing().effects[1].clone());
        assert!((effect.bounce() * effect.duration() - 200.0).abs() < 1.0, "{}", effect.bounce());
        stage.press("Remove");
        assert_eq!(order(&stage), [two]);
        stage.close();
    });
}

#[test]
fn shapes_are_hidden_and_named_in_the_selection_pane() {
    run(|| {
        let stage = stage();
        let (one, two) = (stage.add("One"), stage.add("Two"));
        stage.execute(C::SelectionPane);
        let list = stage.all::<ListBox>().remove(0);
        // The front is first.
        list.set_selected_index(1);
        settle();
        assert_eq!(stage.session.read(|editor| editor.selection().shapes.clone()), [one]);
        stage.press("👁");
        assert!(stage.session.read(|editor| editor.sheet().shape(two).unwrap().is_hidden));
        stage.press("Show All");
        assert!(!stage.session.read(|editor| editor.sheet().shape(two).unwrap().is_hidden));
        stage.close();
    });
}

#[test]
fn comments_are_written_answered_and_deleted() {
    run(|| {
        let stage = stage();
        stage.execute(C::NewComment);
        stage.window.key_text_input("Is this right?");
        stage.press("Post");
        let comments = || stage.session.read(|editor| editor.comments());
        assert_eq!(comments()[0].text.text(), "Is this right?");
        stage.press("Reply");
        stage.window.key_text_input("Yes");
        stage.press("Post");
        assert_eq!(comments()[0].replies[0].text.text(), "Yes");
        stage.press("Resolve");
        assert_ne!(comments()[0].status, ferroui_presentation::model::CommentStatus::Active);
        stage.press("Reopen");
        stage.execute(C::NewSlide);
        stage.execute(C::NextComment);
        assert_eq!(stage.session.read(|editor| editor.slide()), Some(0));
        stage.execute(C::DeleteComment);
        assert!(comments().is_empty());
        stage.close();
    });
}

#[test]
fn questions_do_what_they_ask_for() {
    run(|| {
        let stage = stage();
        let id = stage.add("Here");
        stage.select(&[id]);
        // An address on the web without its scheme.
        stage.execute(C::InsertLink);
        assert!(stage.control.has_dialog());
        stage.window.key_text_input("www.example.com/page");
        stage.key(Key::Enter, NONE);
        assert!(!stage.control.has_dialog());
        let link = stage.session.read(|editor| editor.link()).map(|(action, _)| action);
        assert_eq!(link, Some(LinkAction::Open("https://www.example.com/page".into())));
        // Escape leaves everything as it is.
        stage.execute(C::InsertLink);
        stage.window.key_text_input("other");
        stage.key(Key::Escape, NONE);
        assert!(!stage.control.has_dialog());
        assert_eq!(stage.session.read(|editor| editor.link()).map(|(action, _)| action), link);

        // What the pointer does without a click is beside the link, and can be taken away.
        stage.execute(C::HoverAction);
        stage.window.key_text_input("www.example.com/other");
        stage.key(Key::Enter, NONE);
        let over = || stage.session.read(|editor| editor.hover_link()).map(|(action, _)| action);
        assert_eq!(over(), Some(LinkAction::Open("https://www.example.com/other".into())));
        assert_eq!(stage.session.read(|editor| editor.link()).map(|(action, _)| action), link);
        stage.execute(C::HoverAction);
        stage.press("Remove");
        assert_eq!(over(), None);
        assert_eq!(stage.session.read(|editor| editor.link()).map(|(action, _)| action), link);

        stage.execute(C::HeaderFooter);
        stage
            .all::<CheckBox>()
            .iter()
            .filter(|check| check.is_effectively_visible())
            .for_each(|check| check.set_is_checked(Some(true)));
        stage.press("Apply to All");
        let footers = stage.session.read(|editor| editor.footers());
        assert!(footers.has_number && matches!(footers.date, Some(FooterDate::Today(kind)) if kind == "datetime1"));

        stage.execute(C::SlideSize);
        let sizes = stage.all::<ComboBox>();
        sizes.iter().find(|choice| choice.items().count() == 9).unwrap().set_selected_index(1);
        stage.control.accept_dialog();
        settle();
        assert_eq!(stage.session.read(|editor| editor.document().slide_size()), (9_144_000, 6_858_000));

        stage.execute(C::ShowSettings);
        let kinds = stage.all::<ComboBox>();
        kinds.iter().find(|choice| choice.items().count() == 3).unwrap().set_selected_index(2);
        stage.control.accept_dialog();
        let settings =
            stage.session.read(|editor| editor.document().show_properties()).map(|known| ShowSettings::read(&known));
        assert_eq!(settings.map(|settings| settings.kind), Some(ShowKind::Kiosk));

        stage.execute(C::AddSection);
        stage.window.key_text_input("Begin");
        stage.key(Key::Enter, NONE);
        assert_eq!(&*stage.session.read(|editor| editor.document().sections()[0].name.to_string()), "Begin");

        stage.execute(C::NewSlide);
        stage.execute(C::CustomShows);
        let slides = stage.all::<ListBox>().into_iter().find(|list| list.items().count() == 2).unwrap();
        slides.selection().select(1);
        stage.control.accept_dialog();
        let shows = stage.session.read(|editor| editor.document().custom_shows());
        assert_eq!((shows.len(), shows[0].slides.len(), &*shows[0].name), (1, 1, "Custom Show 1"));
        stage.close();
    });
}

#[test]
fn zooms_are_inserted_and_changed() {
    run(|| {
        let stage = stage();
        let list = || stage.all::<ListBox>().into_iter().find(|list| list.items().count() > 1).unwrap();
        let status = || stage.control.status().unwrap();
        (0..3).for_each(|_| stage.execute(C::NewSlide));
        stage.execute(C::FirstSlide);
        assert!(!status().is_enabled(C::InsertSectionZoom), "there are no sections");
        stage.execute(C::InsertSlideZoom);
        assert_eq!(list().items().count(), 4);
        list().selection().select(2);
        stage.control.accept_dialog();
        settle();
        let zoom = || stage.session.read(|editor| editor.zoom()).unwrap();
        assert!(!zoom().returns && status().is_checked(C::ZoomTransition) && !status().is_enabled(C::ResetZoomPicture));
        stage.execute(C::ReturnToZoom);
        stage.execute(C::ZoomTransition);
        assert!(zoom().returns && zoom().duration.is_none() && status().is_checked(C::ReturnToZoom));
        stage.execute(C::FormatPane);
        let sections = stage.all::<Expander>().into_iter().filter(|section| section.is_visible());
        let headers: Vec<String> =
            sections.filter_map(|section| section.header()?.downcast_ref::<String>().cloned()).collect();
        assert!(headers.iter().any(|header| header == "Zoom"), "{headers:?}");

        // What is saved shows the slides as they are, and there is nothing more to undo or to save.
        let picture = |document: &ferroui_presentation::model::Presentation| {
            let sheet = document.slide(0);
            let mut found = None;
            sheet.visit(&mut |shape| {
                if let (Some(_), Some(fill)) = (&shape.zoom, shape.picture_fill()) {
                    found = sheet.resolve(fill.blip.embed.as_deref().unwrap());
                }
            });
            found.unwrap()
        };
        let before = picture(&stage.session.document());
        stage.session.edit(|editor| {
            editor.change_document("Title", |document| {
                document.change_slide(2, |sheet| sheet.shapes.clear());
                let mut shape = ferroui_presentation::model::Shape::new(
                    ferroui_drawingml::properties::Geometry::rectangle(),
                    ferroui_drawingml::transform::EmuRect::new(0, 0, 9_144_000, 5_143_500),
                );
                shape.properties_mut().fill =
                    Some(ferroui_drawingml::fill::Fill::Solid(ferroui_drawingml::color::DrawingColor::rgb(0xFF_0000)));
                document.change_slide(2, |sheet| sheet.add_shape(shape, "Red"));
                true
            })
        });
        let version = stage.session.read(|editor| editor.version());
        assert_ne!(picture(&stage.session.document()), before);
        assert_eq!(stage.session.read(|editor| editor.version()), version);

        stage.execute(C::InsertSummaryZoom);
        list().selection().select(1);
        list().selection().select(3);
        stage.control.accept_dialog();
        settle();
        let (slides, sections) = stage.session.read(|editor| {
            let document = editor.document();
            (document.slide_count(), document.sections().len())
        });
        assert_eq!((slides, sections, status().slide), (5, 4, Some(1)));
        assert!(status().is_enabled(C::InsertSectionZoom) && zoom().returns);
        stage.execute(C::InsertSectionZoom);
        list().selection().select(3);
        stage.control.accept_dialog();
        settle();
        assert!(matches!(zoom().target, ferroui_presentation::model::ZoomTarget::Section(_)));
        stage.close();
    });
}

#[test]
fn charts_are_changed_in_the_pane_and_the_menu() {
    run(|| {
        let stage = stage();
        stage.session.edit(|editor| editor.insert_chart(ChartKind::Column(Stacking::None)));
        stage.execute(C::FormatPane);
        let sections = || -> Vec<String> {
            let shown = stage.all::<Expander>().into_iter().filter(|section| section.is_visible());
            shown.filter_map(|section| section.header()?.downcast_ref::<String>().cloned()).collect()
        };
        let select = |part: Part| {
            stage.session.edit(|editor| editor.select_chart_part(Some(part)));
            settle();
        };
        let has = |name: &str| sections().iter().any(|section| section == name);
        assert!(has("Chart Options") && has("Size & Position") && !has("Axis Options"));
        let space = || stage.session.read(|editor| editor.laid_chart().unwrap().space.clone());
        let values = space().chart.plot.axes.iter().find(|axis| axis.kind == AxisKind::Value).unwrap().id;
        select(Part::Axis(values));
        assert!(has("Axis Options") && !has("Chart Options") && !has("Size & Position"));
        let row = |name: &str| {
            let labels = stage.all::<TextBlock>();
            let is_it =
                |label: &&Ref<TextBlock>| label.text().as_deref() == Some(name) && label.is_effectively_visible();
            labels.iter().find(is_it).unwrap_or_else(|| panic!("no {name}")).visual_parent().unwrap()
        };
        let input = |name: &str| {
            let mut found = Vec::new();
            all::<TextBox>(&row(name), &mut found);
            found.remove(0)
        };
        let write = |name: &str, text: &str| {
            let input = input(name);
            input.focus();
            settle();
            input.set_text(Some(text));
            stage.key(Key::Enter, NONE);
        };
        write("Maximum", "12");
        write("Format code", "0.0");
        let axis = || space().axis(values).cloned().unwrap();
        assert_eq!((axis().maximum, axis().minimum), (Some(12.0), None));
        assert_eq!(axis().number_format.as_deref(), Some("0.0"));
        write("Maximum", "");
        assert_eq!(axis().maximum, None);
        let choose = |name: &str, index: i32| {
            // A section can have the name of its first row.
            let mut found = Vec::new();
            for label in stage.all::<TextBlock>() {
                if label.text().as_deref() == Some(name) && label.is_effectively_visible() {
                    all::<ComboBox>(&label.visual_parent().unwrap(), &mut found);
                }
            }
            found[0].set_selected_index(index);
            settle();
        };
        choose("Major tick marks", 3);
        choose("Labels", 1);
        choose("Display units", 2);
        assert_eq!((axis().major_tick, axis().tick_labels), (TickMark::Cross, TickLabels::High));
        assert!(axis().display_unit.is_some_and(|unit| unit.divisor == 1_000.0 && unit.label.is_some()));
        choose("Display units", 0);
        assert_eq!(axis().display_unit, None);
        choose("Other axis crosses", 3);
        write("Crosses at", "2.5");
        assert_eq!(space().axis(axis().crosses_axis).unwrap().crossing, Crossing::At(2.5));

        select(Part::Series { group: 0, series: 1 });
        assert!(has("Series Options") && has("Fill") && !has("Label Options"));
        let mut found = Vec::new();
        all::<NumericUpDown>(&row("Gap width"), &mut found);
        found[0].set_numeric_value(Some(ferroui_base::utilities::Decimal::from_f64(40.0)));
        assert_eq!(space().chart.plot.groups[0].gap_width, 40.0);
        stage.session.edit(|editor| editor.set_chart_series_kind(1, ChartKind::ALL[0], true));
        settle();
        assert_eq!(space().chart.plot.groups.len(), 2);
        assert_eq!(
            stage.session.read(|editor| editor.chart_series_kind()).map(|(index, _, other)| (index, other)),
            Some((2, true))
        );

        // A fill can be automatic, and "No fill" can be chosen after it.
        let fill = || space().series().nth(1).unwrap().1.properties.fill.clone();
        let check = |name: &str| {
            let has_name = |check: &Ref<CheckBox>| {
                check.content().and_then(|text| text.downcast_ref::<String>().cloned()).as_deref() == Some(name)
            };
            let mut found = stage.all::<CheckBox>().into_iter().filter(has_name);
            found.find(|check| check.is_effectively_visible()).unwrap_or_else(|| panic!("no {name}"))
        };
        select(Part::Series { group: 0, series: 1 });
        choose("Fill", 6);
        assert_eq!(fill(), None);
        choose("Fill", 0);
        assert_eq!(fill(), Some(Fill::None));

        // A line has marks, and can be a curve.
        let line = ChartKind::Line { stacking: Stacking::None, has_markers: true };
        stage.session.edit(|editor| editor.set_chart_series_kind(2, line, false));
        settle();
        let series = || space().series().nth(2).unwrap().1.clone();
        select(Part::Series { group: 1, series: 0 });
        choose("Marker", 4);
        let mut found = Vec::new();
        all::<NumericUpDown>(&row("Marker size"), &mut found);
        found[0].set_numeric_value(Some(ferroui_base::utilities::Decimal::from_f64(9.0)));
        let marker = series().marker.unwrap();
        assert_eq!((marker.symbol, marker.size), (Some(MarkerSymbol::Diamond), Some(9.0)));
        check("Smoothed line").set_is_checked(Some(true));
        assert!(series().is_smooth);

        // The data has as many categories as it had series before.
        let size = || space().series().map(|(_, series)| series.values.values.len()).collect::<Vec<_>>();
        stage.execute(C::Undo);
        assert_eq!(size(), [4; 3]);
        stage.execute(C::SwitchRowColumn);
        assert_eq!(size(), [3; 4]);

        // A title is asked for, or written in the pane.
        select(Part::Title);
        stage.execute(C::EditChartTitle);
        assert!(stage.control.has_dialog());
        stage.window.key_press(Key::A, RawInputModifiers::CONTROL, ferroui_base::input::PhysicalKey::None, None);
        stage.window.key_text_input("Sales");
        stage.key(Key::Enter, NONE);
        assert_eq!(stage.session.read(|editor| editor.chart_title_text()).as_deref(), Some("Sales"));
        write("Text", "Costs");
        assert_eq!(stage.session.read(|editor| editor.chart_title_text()).as_deref(), Some("Costs"));

        // Every choice of the menus can be taken.
        let run = |name: &str, part: Part, wanted: &str| {
            select(part);
            type Run = Rc<dyn Fn(&PresentationEditor)>;
            fn find(entries: Vec<Entry>, wanted: &str) -> Option<Run> {
                entries.into_iter().find_map(|entry| match entry {
                    Entry::Other(name, _, run) if name == wanted => Some(run),
                    Entry::Menu(_, entries) => find(entries, wanted),
                    _ => None,
                })
            }
            let menu = stage.control.canvas_menu();
            let inner = menu.into_iter().find_map(|entry| match entry {
                Entry::Menu(own, entries) if own == name => Some(entries),
                _ => None,
            });
            find(inner.unwrap_or_else(|| panic!("no {name}")), wanted).unwrap_or_else(|| panic!("no {wanted}"))(
                &stage.control,
            );
            settle();
        };
        run("Chart Elements", Part::Series { group: 0, series: 0 }, "Outside End");
        assert!(has("Label Options"));
        run("Series Chart Type", Part::Series { group: 0, series: 0 }, "Line");
        assert_eq!(space().chart.plot.groups.len(), 2);
        run("Select", Part::PlotArea, "Legend");
        assert_eq!(stage.session.read(|editor| editor.chart_part()), Some(Part::Legend));
        assert!(has("Legend Options"));
        stage.close();
    });
}

/// The labels of a menu, with those of the menus in it.
fn labels(entries: &[Entry], found: &mut Vec<String>) {
    for entry in entries {
        match entry {
            Entry::Command(command) => found.push(command.label().to_owned()),
            Entry::Menu(name, entries) => {
                found.push((*name).to_owned());
                labels(entries, found);
            }
            Entry::Other(name, ..) => found.push(name.clone()),
            Entry::Line => {}
        }
    }
}

#[test]
fn menus_are_about_what_is_selected() {
    run(|| {
        let stage = stage();
        let menu = |entries: Vec<Entry>| {
            let mut found = Vec::new();
            labels(&entries, &mut found);
            found
        };
        let has = |menu: &[String], name: &str| menu.iter().any(|label| label == name);
        let empty = menu(stage.control.canvas_menu());
        assert!(has(&empty, "Layout") && has(&empty, "Title Slide") && !has(&empty, "Group"));
        let id = stage.add("Text");
        stage.select(&[id]);
        let shape = menu(stage.control.canvas_menu());
        assert!(has(&shape, "Edit Points") && !has(&shape, "Merge Shapes"));
        assert!(has(&shape, "Group") && !has(&shape, "Crop") && !has(&shape, "Merge Cells"));
        stage.session.edit(|editor| editor.edit_shape(TextPlace { shape: id, cell: None }, true));
        assert!(has(&menu(stage.control.canvas_menu()), "Bullets"));
        stage.session.edit(|editor| editor.insert_table(2, 2, None, BuiltInStyle::DEFAULT));
        assert!(has(&menu(stage.control.canvas_menu()), "Merge Cells"));
        for target in [ListTarget::Slides, ListTarget::Section(0), ListTarget::Masters] {
            assert!(menu(stage.control.list_menu(&target)).len() > 3);
        }
        // The menu opens where the slide is clicked with the right button.
        let canvas = stage.control.slide_editor().canvas().clone();
        let at = canvas.translate_point(middle(&canvas), &stage.window).unwrap();
        stage.window.mouse_move(at, NONE);
        stage.window.mouse_down(at, ferroui_base::input::MouseButton::Right, RawInputModifiers::NONE);
        stage.window.mouse_up(at, ferroui_base::input::MouseButton::Right, RawInputModifiers::NONE);
        settle();
        stage.close();
    });
}

#[test]
fn an_application_takes_over_a_command() {
    run(|| {
        let stage = stage();
        let (asked, changed) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
        let count = Rc::clone(&asked);
        let request = stage.control.command_requested(move |request| {
            if request.command == C::ShowFromStart {
                count.set(count.get() + 1);
                request.handle();
            }
        });
        let count = Rc::clone(&changed);
        let status = stage.control.status_changed(move || count.set(count.get() + 1));
        stage.control.slide_editor().canvas().focus();
        stage.key(Key::F5, NONE);
        assert_eq!(asked.get(), 1);
        // Several changes at once are told once.
        settle();
        let before = changed.get();
        stage.session.edit(|editor| editor.new_slide(None));
        stage.session.edit(|editor| editor.new_slide(None));
        settle();
        assert_eq!(changed.get(), before + 1);
        drop((request, status));
        stage.key(Key::F5, NONE);
        assert_eq!(asked.get(), 1);
        stage.close();
    });
}

#[test]
fn slides_are_exported_as_pictures() {
    run(|| {
        let stage = stage();
        let id = stage.add("Text");
        let options = crate::ExportOptions { scale: 0.5, ..Default::default() };
        let slide = stage.session.slide_png(0, options).unwrap();
        // The width and the height in the header of a PNG file.
        let size = |data: &[u8]| [16, 20].map(|at| u32::from_be_bytes(data[at..at + 4].try_into().unwrap()));
        assert_eq!(size(&slide), [640, 360]);
        assert!(stage.session.selection_png(options).is_some());
        stage.select(&[id]);
        let shape = stage.session.selection_png(options).unwrap().unwrap();
        assert!((150..160).contains(&size(&shape)[0]), "{:?}", size(&shape));
        stage.select(&[]);
        assert!(stage.session.selection_png(options).is_none());

        // An SVG picture of the slide looks as the slide does. It is put on another one to see it.
        stage.session.edit(|editor| {
            let sheet = editor.sheet();
            let mut shape = Shape::clone(sheet.shape(id).unwrap());
            shape.style = None;
            let gradient = GradientFill::linear(45.0, [0xFF_0000, 0x00_80FF].map(DrawingColor::rgb));
            shape.properties_mut().fill = Some(Fill::Gradient(Box::new(gradient)));
            editor.insert_shape("Insert Shape", shape, "Gradient");
            editor.move_shapes(3 * EMU_PER_INCH, EMU_PER_INCH);
            editor.rotate_shapes(30.0);
        });
        let svg = stage.session.slide_svg(0, options).unwrap();
        assert!(svg.contains("aria-label=\"Text\"") && svg.contains("<linearGradient"), "{svg}");
        let pixels = |slide: usize| {
            stage.session.edit(|editor| editor.set_view(SheetRef::Slide(slide)));
            crate::export::pixels_of(&stage.session).unwrap().2
        };
        let before = pixels(0);
        stage.session.edit(|editor| editor.new_slide(Some((0, 6))));
        let picture = stage.session.edit(|editor| {
            let picture = editor.insert_picture(&svg.as_bytes().into(), "slide.svg", Some(Point::new(640.0, 360.0)));
            let whole = Transform2D::new(EmuRect::new(0, 0, 12_192_000, 6_858_000));
            assert!(editor.set_transform("Size", picture.unwrap(), whole));
            picture
        });
        assert!(picture.is_some());
        let after = pixels(1);
        assert!(before.iter().any(|value| *value != 255));
        let differences = before.iter().zip(&after).map(|(one, two)| f64::from(one.abs_diff(*two)));
        let mean = differences.sum::<f64>() / before.len() as f64;
        assert!(mean < 0.2, "{mean}");
        for is_video in [true, false] {
            let (_, poster) = crate::export::poster(is_video).unwrap();
            assert!(stage.session.read(|editor| editor.image_size(&poster)).is_some());
        }
        stage.close();
    });
}

#[test]
fn another_presentation_takes_the_place_of_one() {
    run(|| {
        let stage = stage();
        stage.execute(C::NewSlide);
        stage.control.set_view(EditorView::Outline);
        stage.control.show_pane(Some(EditorPane::Comments));
        stage.session.open(Presentation::new(), None);
        settle();
        assert_eq!(stage.slide_count(), 1);
        stage.control.set_session(None);
        settle();
        assert!(stage.control.status().is_none() && !stage.control.execute(C::NewSlide));
        stage.close();
    });
}

#[test]
fn a_screen_reader_reads_the_text_of_a_slide() {
    use ferroui_controls::automation::peers::ControlAutomationPeer;
    use ferroui_controls::automation::provider::{
        ITextProvider, ITextProvider2, ITextRangeProvider, TextAttribute, TextAttributeValue, TextUnit,
    };
    fn read(range: &Rc<dyn ITextRangeProvider>) -> String {
        range.get_text(None).unwrap()
    }

    run(|| {
        let stage = stage();
        let one = stage.add("One two\nthree");
        let (row, picture) = stage.session.edit(|editor| {
            let row = editor.insert_table(1, 2, None, BuiltInStyle::DEFAULT).unwrap();
            (row, editor.insert_picture(&Arc::from(PICTURE), "two", None).unwrap())
        });
        let cell = TextPlace { shape: row, cell: Some((0, 1)) };
        stage.session.edit(|editor| {
            editor.select(Selection::text(cell, TextSelection::default()));
            editor.insert_text("cell")
        });
        settle();
        let canvas = stage.control.slide_editor().canvas().clone();
        let peer = ControlAutomationPeer::create_peer_for_element(&canvas);
        let text = peer.get_provider::<dyn ITextProvider>().unwrap();
        let all = text.document_range().unwrap();
        let start = read(&all).find("One two").unwrap();
        assert!(read(&all).ends_with("One two\nthree\n\ncell\n\u{FFFC}\n"), "{:?}", read(&all));
        let caret = peer.get_provider::<dyn ITextProvider2>().unwrap().get_caret_range().unwrap().range.unwrap();
        assert_eq!(caret.text_offsets().unwrap(), Some(start + 19..start + 19));
        for (unit, wanted) in [
            (TextUnit::Word, "two"),
            (TextUnit::Line, "One two\n"),
            (TextUnit::Paragraph, "One two\n"),
            (TextUnit::Format, "One two\n"),
        ] {
            let range = text.range_from_offsets(start + 5..start + 5).unwrap().unwrap();
            range.expand_to_enclosing_unit(unit).unwrap();
            assert_eq!(read(&range), wanted, "{unit:?}");
        }

        // What is under a point, and where text is.
        let found = all.find_text("THREE", false, true).unwrap().unwrap();
        let place = found.get_bounding_rectangles().unwrap()[0];
        let hit = text.range_from_point(place.center()).unwrap().text_offsets().unwrap().unwrap();
        assert!((start + 9..start + 12).contains(&hit.start), "{hit:?}");
        assert_eq!(text.get_visible_ranges().unwrap().len(), 1);

        // The selection goes both ways.
        let told = Rc::new(Cell::new(0));
        let count = Rc::clone(&told);
        let watch = text.text_selection_changed(Rc::new(move || count.set(count.get() + 1))).unwrap();
        let word = all.find_text("two", false, false).unwrap().unwrap();
        word.select().unwrap();
        assert!(told.get() > 0);
        watch.dispose();
        stage.execute(C::Bold);
        assert_eq!(read(&text.get_selection().unwrap()[0]), "two");
        let bold = |range: &Rc<dyn ITextRangeProvider>| range.get_attribute_value(TextAttribute::FontWeight).unwrap();
        assert_eq!((bold(&word), bold(&all)), (TextAttributeValue::Integer(700), TextAttributeValue::Mixed));
        assert!(text.replace_text(start + 4..start + 7, "2").unwrap());
        assert!(read(&text.document_range().unwrap()).contains("One 2\nthree\n"));
        // A range over several shapes selects them.
        text.range_from_offsets(start..start + 17).unwrap().unwrap().select().unwrap();
        assert_eq!(stage.session.read(|editor| editor.selection().shapes.clone()), [one, row]);

        // The shapes are in the text.
        let all = text.document_range().unwrap();
        let children = all.get_children().unwrap();
        assert_eq!(children, peer.get_children().to_vec());
        let table = children.iter().rev().nth(1).unwrap();
        assert_eq!(read(&text.range_from_child(table).unwrap()), "\ncell\n");
        let sign = text.range_from_child(children.last().unwrap()).unwrap();
        assert_eq!(read(&sign), "\u{FFFC}\n");
        sign.select().unwrap();
        assert_eq!(stage.session.read(|editor| editor.selection().single()), Some(picture));
        stage.control.set_is_read_only(true);
        assert!(!text.replace_text(start..start + 3, "x").unwrap_or(false));
        stage.close();
    });
}

#[test]
fn a_screen_reader_finds_and_changes_what_is_on_a_slide() {
    use ferroui_controls::automation::peers::{AutomationControlType, AutomationPeer, ControlAutomationPeer};
    use ferroui_controls::automation::provider::{ISelectionItemProvider, ISelectionProvider, IValueProvider};

    run(|| {
        let stage = stage();
        let one = stage.add("One");
        let table = stage.session.edit(|editor| editor.insert_table(2, 3, None, BuiltInStyle::DEFAULT)).unwrap();
        stage.session.edit(|editor| editor.select(Selection::default()));
        settle();
        let canvas = stage.control.slide_editor().canvas().clone();
        let peer = ControlAutomationPeer::create_peer_for_element(&canvas);
        assert_eq!(peer.get_automation_control_type(), AutomationControlType::Document);
        assert!(peer.get_name().starts_with("Slide 1"), "{}", peer.get_name());

        let told = Rc::new(Cell::new(0));
        let count = Rc::clone(&told);
        let changed = peer.children_changed(move || count.set(count.get() + 1));
        let find = |kind: AutomationControlType, name: &str| -> Ref<AutomationPeer> {
            let all = peer.get_children();
            let named = |child: &&Ref<AutomationPeer>| {
                child.get_automation_control_type() == kind && child.get_name().starts_with(name)
            };
            all.iter().find(named).cloned().unwrap_or_else(|| panic!("there is no {name}"))
        };
        let shape = find(AutomationControlType::Edit, "Rectangle");
        let value = shape.get_provider::<dyn IValueProvider>().unwrap();
        assert_eq!((value.value().as_deref(), value.is_read_only()), (Some("One"), false));
        value.set_value(Some("Another\nText")).unwrap();
        assert_eq!(value.value().as_deref(), Some("Another\nText"));
        value.set_value(Some("")).unwrap();
        assert_eq!(value.value().as_deref(), Some(""));
        stage.execute(C::Undo);
        stage.execute(C::Undo);
        assert_eq!(value.value().as_deref(), Some("One"));

        stage.select(&[]);

        // Where it is in the window, and that it can be selected.
        let bounds = stage.session.read(|editor| editor.laid().shape(one).unwrap().bounds());
        let corner = canvas.translate_point(canvas.to_canvas(bounds.position()), &stage.window).unwrap();
        let place = shape.get_bounding_rectangle();
        assert!((place.x - corner.x).abs() < 1.0 && (place.y - corner.y).abs() < 1.0, "{place:?} {corner:?}");
        let item = shape.get_provider::<dyn ISelectionItemProvider>().unwrap();
        assert!(!item.is_selected());
        item.select().unwrap();
        assert!(item.is_selected());
        let grid = find(AutomationControlType::Table, "Table");
        grid.get_provider::<dyn ISelectionItemProvider>().unwrap().add_to_selection().unwrap();
        assert_eq!(stage.session.read(|editor| editor.selection().shapes.clone()), [one, table]);
        assert_eq!(
            peer.get_provider::<dyn ISelectionProvider>().unwrap().get_selection(),
            [shape.clone(), grid.clone()]
        );

        let cells = grid.get_children();
        assert_eq!(cells.len(), 6);
        assert_eq!(cells[4].get_name(), "Row 2, Column 2");
        assert_eq!(cells[4].get_parent(), Some(grid));
        cells[4].get_provider::<dyn IValueProvider>().unwrap().set_value(Some("42")).unwrap();
        assert_eq!(cells[4].get_name(), "42");
        cells[4].get_provider::<dyn ISelectionItemProvider>().unwrap().select().unwrap();
        let selected = stage.session.read(|editor| editor.selection().cells).unwrap();
        assert!(selected.contains(1, 1) && !selected.contains(0, 0));

        // A shape that is gone has no more to say.
        assert_eq!(told.get(), 0);
        stage.select(&[one]);
        stage.execute(C::Delete);
        assert_eq!(told.get(), 1);
        assert!(!shape.is_element_available());
        assert_eq!(shape.get_provider::<dyn IValueProvider>().and_then(|value| value.value()), None);
        drop(changed);

        // The list has every slide.
        stage.session.edit(|editor| editor.duplicate_slides());
        settle();
        let panel = stage.control.slide_list().panel().clone();
        let slides = ControlAutomationPeer::create_peer_for_element(&panel).get_children();
        assert_eq!(slides.len(), stage.session.read(|editor| editor.document().slide_count()));
        assert!(slides[1].get_name().starts_with("Slide 2"));
        slides[0].get_provider::<dyn ISelectionItemProvider>().unwrap().select().unwrap();
        assert_eq!(stage.session.read(|editor| editor.view()), SheetRef::Slide(0));
        stage.close();
    });
}

#[test]
fn smart_art_is_edited_on_the_slide_and_in_its_pane() {
    run(|| {
        let stage = stage();
        let frame = stage
            .session
            .edit(|editor| editor.insert_diagram(LayoutKind::BasicBlockList, &[(0, "One"), (0, "Two"), (0, "Three")]));
        let frame = frame.unwrap();
        settle();
        let texts = || {
            let outline = stage.session.read(|editor| editor.diagram_outline()).unwrap_or_default();
            outline.into_iter().map(|entry| entry.text).collect::<Vec<_>>()
        };
        let selected = || stage.session.read(|editor| editor.selection().shapes.clone());
        let canvas = stage.control.slide_editor().canvas();
        let at = |x: f64, y: f64| {
            let bounds = stage.session.read(|editor| editor.laid().shape(frame).unwrap().bounds());
            let point = Point::new(bounds.x + bounds.width * x, bounds.y + bounds.height * y);
            canvas.translate_point(canvas.to_canvas(point), &stage.window).unwrap()
        };
        // A click takes a shape of the graphic at once, and its empty ground the whole.
        let node = stage.session.read(|editor| {
            let laid = editor.laid();
            let shapes = &laid.shape(frame).unwrap().children;
            let first = shapes.iter().find(|laid| laid.shape.text.is_some()).unwrap();
            (first.shape.id, first.bounds())
        });
        let edge = Point::new(node.1.x + 6.0, node.1.y + 6.0);
        let edge = canvas.translate_point(canvas.to_canvas(edge), &stage.window).unwrap();
        stage.click_window(at(0.01, 0.01), NONE);
        assert_eq!(selected(), [frame]);
        stage.click_window(edge, NONE);
        assert_eq!(selected(), [node.0]);
        let status = stage.control.status().unwrap();
        assert!(status.diagram.unwrap().has_node && status.is_enabled(C::AddNodeBelow));
        assert!(!status.is_enabled(C::DiagramPicture) && !status.is_enabled(C::AddAssistant));
        stage.execute(C::MoveNodeDown);
        assert_eq!(texts(), ["Two", "One", "Three"]);
        stage.execute(C::AddNodeAfter);
        assert_eq!(texts(), ["Two", "One", "", "Three"]);
        // What is typed goes into the new shape, and is seen in the pane.
        stage.execute(C::DiagramTextPane);
        let outline = stage.all::<DiagramOutline>().pop().unwrap();
        assert_eq!(outline.inputs().len(), 4);
        canvas.focus();
        stage.window.key_text_input("New");
        settle();
        assert_eq!(texts(), ["Two", "One", "New", "Three"]);
        assert_eq!(outline.inputs()[2].text().as_deref(), Some("New"));
        // What is typed in the pane is one step, and seen on the slide.
        outline.go_to(0, 3);
        settle();
        for letter in ["x", "y"] {
            stage.window.key_text_input(letter);
            settle();
        }
        assert_eq!(texts(), ["Twoxy", "One", "New", "Three"]);
        stage.key(Key::Tab, NONE);
        assert_eq!(texts().len(), 4);
        stage.execute(C::Undo);
        assert_eq!(outline.inputs()[0].text().as_deref(), Some("Two"));
        assert!(stage.control.status().unwrap().is_checked(C::DiagramTextPane));
        // Without a graphic the pane has no lines.
        stage.session.edit(|editor| editor.select(Selection::shape(frame)));
        stage.execute(C::ReverseDiagram);
        assert!(stage.control.status().unwrap().is_checked(C::ReverseDiagram));
        stage.execute(C::DiagramToShapes);
        assert!(stage.control.status().unwrap().diagram.is_none() && outline.inputs().is_empty());
        stage.close();
    });
}

/// A checker to which every word with a `q` is wrong.
#[derive(Default)]
struct Words {
    right: RefCell<Vec<String>>,
}

impl ISpellChecker for Words {
    fn check_spelling(&self, text: Rc<[u16]>, _: Option<&str>, done: SpellCheckCompletion) {
        let mut errors = Vec::new();
        let mut start = 0;
        for word in text.split(|unit| *unit == 0x20 || *unit == 0x2E) {
            let known = String::from_utf16_lossy(word);
            if known.contains('q') && !self.right.borrow().contains(&known) {
                errors.push(SpellingError::new(start, word.len()));
            }
            start += word.len() + 1;
        }
        done(errors);
    }

    fn suggestions(&self, word: &str, _: Option<&str>) -> Vec<String> {
        vec![word.replace('q', "k"), word.replace('q', "g")]
    }

    fn ignore_word(&self, word: &str) {
        self.right.borrow_mut().push(word.to_owned());
    }

    fn add_to_dictionary(&self, word: &str) {
        self.ignore_word(word);
    }
}

#[test]
fn wrong_words_are_marked_and_corrected() {
    run(|| {
        register_spell_checker(Rc::new(Words::default()));
        let stage = stage();
        assert!(stage.control.notes_box().is_spell_check_enabled());
        let shape = stage.add("A qat and a doq on on the mat");
        let (canvas, session) = (stage.control.slide_editor().canvas(), &stage.session);
        let words = || {
            let mut found = Vec::new();
            session.read(|editor| {
                session.visit_mistakes(editor, &mut |place, range| {
                    found.push(editor.text_body(place).unwrap().text_in(range));
                });
            });
            settle();
            found
        };
        let text = || session.read(|editor| editor.text_body(TextPlace { shape, cell: None }).unwrap().text());
        words();
        assert_eq!(words(), ["qat", "doq", "on"]);
        assert_eq!(canvas.mistakes(session).len(), 3);
        // A word is wrong only when it is done.
        session.edit(|editor| editor.edit_shape(TextPlace { shape, cell: None }, false));
        canvas.focus();
        for letter in [" ", "q", "u"] {
            stage.window.key_text_input(letter);
            settle();
            words();
            assert_eq!(words(), ["qat", "doq", "on"], "after {letter}");
        }
        stage.window.key_text_input(" ");
        settle();
        words();
        assert_eq!(words(), ["qat", "doq", "on", "qu"]);
        // The menu of a wrong word has what may have been meant.
        let pick = |name: &str| {
            let menu = stage.control.canvas_menu();
            let entry = menu.iter().find_map(|entry| match entry {
                Entry::Other(label, _, run) if label == name => Some(Rc::clone(run)),
                _ => None,
            });
            entry.unwrap_or_else(|| panic!("no {name} in the menu"))(&stage.control);
            settle();
            words();
        };
        let find = |misspelled: &str| {
            session.edit(|editor| {
                let found = editor.text_body(TextPlace { shape, cell: None }).unwrap().find(misspelled, true, true);
                editor.select(Selection::text(TextPlace { shape, cell: None }, TextSelection::range(found[0])));
            });
        };
        find("doq");
        pick("dog");
        assert_eq!(text(), "A qat and a dog on on the mat qu ");
        find("qu");
        pick("Ignore");
        assert_eq!(words(), ["qat", "on"]);
        assert!(stage.control.status().unwrap().is_checked(C::SkipSpelling));
        // The pane goes from word to word, also to those on other slides.
        stage.execute(C::DuplicateSlide);
        stage.execute(C::Spelling);
        let sentence = || {
            let shown = stage.all::<TextBlock>().into_iter().filter(|text| text.is_effectively_visible());
            shown.filter_map(|text| text.text()).collect::<Vec<_>>()
        };
        let selected = || {
            session.read(|editor| {
                let (_, text, body) = editor.edited_text().unwrap();
                (editor.slide().unwrap(), body.text_in(text.to_range()))
            })
        };
        assert!(sentence().iter().any(|text| text == "Not in the dictionary"));
        assert_eq!(selected(), (1, "qat".to_owned()));
        stage.press("Change All");
        assert_eq!(selected(), (1, "on".to_owned()));
        stage.press("Delete");
        assert_eq!(selected(), (0, "on".to_owned()));
        assert_eq!(text(), "A kat and a dog on on the mat qu ");
        stage.press("Ignore Once");
        assert!(sentence().iter().any(|text| text.starts_with("The spelling check is complete")), "{:?}", sentence());
        session.edit(|editor| editor.set_view(SheetRef::Slide(1)));
        assert_eq!(text(), "A kat and a dog on the mat qu ");
        stage.execute(C::CheckSpelling);
        assert!(!stage.control.notes_box().is_spell_check_enabled());
        assert!(!session.checks_spelling() && canvas.mistakes(session).is_empty());
        stage.close();
    });
}

#[test]
fn a_final_presentation_is_changed_only_when_the_user_wants_to() {
    run(|| {
        let stage = stage();
        let shape = stage.add("One");
        stage.select(&[shape]);
        assert!(stage.control.status().unwrap().is_enabled(C::Delete));
        stage.execute(C::MarkAsFinal);
        assert_eq!(stage.control.protection(), Some(Protection::Final));
        let status = stage.control.status().unwrap();
        assert!(status.is_checked(C::MarkAsFinal) && !status.is_enabled(C::Delete) && !status.is_enabled(C::Undo));
        assert!(stage.control.slide_editor().is_read_only() && stage.control.notes_box().is_read_only());
        // Not even what the application allows helps.
        stage.control.set_is_read_only(true);
        assert!(!stage.control.status().unwrap().is_enabled(C::EditAnyway));
        stage.control.set_is_read_only(false);
        assert!(stage.control.slide_editor().is_read_only());
        stage.press("Edit Anyway");
        assert_eq!(stage.control.protection(), None);
        assert!(stage.control.status().unwrap().is_enabled(C::Delete) && !stage.control.slide_editor().is_read_only());
        assert!(!stage.session.read(|editor| editor.document().is_final()));
    });
}

#[test]
fn a_file_with_a_password_is_opened_with_it() {
    run(|| {
        let folder = std::env::temp_dir().join(format!("presentation-password-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("secret.pptx");
        let stage = stage();
        std::fs::write(&path, stage.session.document().save().unwrap()).unwrap();
        assert!(stage.control.open_path(&path) && !stage.control.has_dialog());
        stage.execute(C::EncryptWithPassword);
        for input in stage.all::<TextBox>().into_iter().filter(|input| input.password_char() != '\0') {
            input.set_text(Some("one"));
        }
        stage.control.accept_dialog();
        settle();
        assert!(!stage.control.has_dialog() && stage.session.read(|editor| editor.is_modified()));
        stage.execute(C::Save);
        settle();
        assert!(!stage.session.read(|editor| editor.is_modified()));
        assert!(ferroui_openxml_encryption::is_encrypted(&std::fs::read(&path).unwrap()));

        stage.execute(C::NewPresentation);
        assert_eq!(stage.session.document().password(), None);
        assert!(stage.control.open_path(&path) && stage.control.has_dialog());
        stage.window.key_text_input("two");
        stage.key(Key::Enter, NONE);
        assert!(stage.control.has_dialog() && stage.session.path().is_none(), "another password does not open it");
        stage.control.accept_dialog();
        stage.key(Key::Escape, NONE);
        assert!(!stage.control.has_dialog() && stage.session.path().is_none());
        assert!(stage.control.open_path(&path));
        stage.window.key_text_input("one");
        stage.key(Key::Enter, NONE);
        assert!(!stage.control.has_dialog());
        assert_eq!(stage.session.path().as_deref(), Some(&*path));
        assert_eq!(stage.session.document().password(), Some("one"));
        std::fs::remove_dir_all(&folder).unwrap();
    });
}

#[test]
fn a_strict_file_stays_one() {
    run(|| {
        let folder = std::env::temp_dir().join(format!("presentation-strict-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("strict.pptx");
        let stage = stage();
        stage.add("One");
        assert!(!stage.session.is_strict());
        let is_strict = || {
            let file = ferroui_openxml::Package::open(std::fs::read(&path).unwrap()).unwrap();
            assert_eq!(Presentation::open(std::fs::read(&path).unwrap()).unwrap().is_strict(), file.is_strict());
            file.is_strict()
        };
        stage.session.set_strict(true);
        std::fs::write(&path, stage.session.document().save().unwrap()).unwrap();
        assert!(is_strict());

        stage.execute(C::NewPresentation);
        stage.press("Don't Save");
        assert!(!stage.session.is_strict() && stage.control.open_path(&path) && stage.session.is_strict());
        stage.add("Two");
        stage.execute(C::Save);
        settle();
        assert!(!stage.session.read(|editor| editor.is_modified()) && is_strict());
        // A step back does not change the form of the file.
        stage.execute(C::Undo);
        stage.session.set_strict(false);
        stage.execute(C::Save);
        settle();
        assert!(!is_strict());
        std::fs::remove_dir_all(&folder).unwrap();
    });
}

#[test]
fn what_was_not_saved_is_recovered() {
    run(|| {
        let folder = std::env::temp_dir().join(format!("presentation-recovery-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let (place, path) = (folder.join("copies"), folder.join("deck.pptx"));
        let files = || std::fs::read_dir(&place).map_or(0, Iterator::count);
        let hour = std::time::Duration::from_secs(3_600);
        let stage = stage();
        assert!(!stage.control.status().unwrap().is_enabled(C::RecoverPresentations));
        stage.control.set_recovery(Some(&place), hour);
        stage.control.write_recovery().unwrap();
        assert_eq!(files(), 0, "nothing was changed");
        std::fs::write(&path, stage.session.document().save().unwrap()).unwrap();
        assert!(stage.control.open_path(&path));

        // The copy goes when the changes are saved.
        stage.add("One");
        stage.control.write_recovery().unwrap();
        stage.control.write_recovery().unwrap();
        assert_eq!(files(), 3);
        stage.execute(C::Save);
        settle();
        assert_eq!(files(), 1);

        // Somebody else left copies behind: one of a file, and one of a presentation that is in none.
        let count = || stage.session.read(|editor| editor.document().slide(0).shapes.len());
        let shapes = count();
        stage.add("Two");
        for (name, path) in [("deck.pptx", Some(&*path)), ("Plans", None)] {
            let mut copy = ferroui_controls_office::RecoveryCopy::new(&place).unwrap();
            let document = stage.session.document();
            copy.write(name, path, move || document.save().map_err(std::io::Error::other)).unwrap();
            copy.keep();
        }
        stage.execute(C::Undo);
        stage.execute(C::NewPresentation);
        stage.execute(C::RecoverPresentations);
        assert!(stage.control.has_dialog());
        let list = stage.all::<ferroui_controls::ListBox>();
        let list = list.iter().find(|list| list.item_count() == 2).expect("both are offered");
        let own = (0..2).find(|index| {
            let row = list.container_from_index(*index).unwrap();
            let texts = row.get_visual_descendants().into_iter().filter_map(|it| it.cast::<TextBlock>());
            texts.into_iter().any(|text| text.text().as_deref() == Some("Plans"))
        });
        list.set_selected_index(own.unwrap());
        stage.press("Delete");
        settle();
        assert!(stage.control.has_dialog(), "one is left");
        stage.press("Open");
        settle();
        assert!(!stage.control.has_dialog());
        assert_eq!(stage.session.path().as_deref(), Some(&*path));
        assert_eq!((count(), stage.session.read(|editor| editor.is_modified())), (shapes + 1, true));
        // It goes on with the same copy.
        assert_eq!(files(), 3);
        stage.execute(C::Save);
        settle();
        assert_eq!(files(), 1);
        stage.execute(C::RecoverPresentations);
        assert!(stage.control.has_dialog(), "says that there is nothing");
        stage.control.close_dialog();

        stage.add("Three");
        stage.control.write_recovery().unwrap();
        stage.execute(C::NewPresentation);
        stage.press("Don't Save");
        settle();
        assert_eq!(files(), 1, "what nobody wants is not kept");
        stage.control.set_recovery(None, hour);
        assert_eq!(files(), 0);
        std::fs::remove_dir_all(&folder).unwrap();
    });
}

#[test]
fn a_password_to_modify_is_asked_for() {
    run(|| {
        let stage = stage();
        stage.add("One");
        stage.execute(C::ModifyPassword);
        let type_both = |first: &str, second: &str| {
            let boxes: Vec<Ref<TextBox>> =
                stage.all::<TextBox>().into_iter().filter(|input| input.password_char() != '\0').collect();
            assert_eq!(boxes.len(), 2);
            boxes[0].set_text(Some(first));
            boxes[1].set_text(Some(second));
            stage.control.accept_dialog();
            settle();
        };
        type_both("one", "two");
        assert!(stage.control.has_dialog(), "two different passwords are no password");
        type_both("one", "one");
        assert!(!stage.control.has_dialog());
        // Who sets the password can go on.
        assert_eq!(stage.control.protection(), None);
        assert!(stage.session.read(|editor| editor.document().has_write_password()));

        let saved = stage.session.document().save().unwrap();
        stage.session.open(Presentation::open(saved).unwrap(), None);
        settle();
        assert_eq!(stage.control.protection(), Some(Protection::Password));
        assert!(stage.control.has_dialog() && stage.control.slide_editor().is_read_only());
        stage.window.key_text_input("two");
        stage.key(Key::Enter, NONE);
        assert!(stage.control.has_dialog() && stage.control.slide_editor().is_read_only());
        stage.key(Key::Escape, NONE);
        assert!(!stage.control.has_dialog() && !stage.control.status().unwrap().is_enabled(C::NewSlide));
        stage.press("Enter Password…");
        stage.window.key_text_input("one");
        stage.key(Key::Enter, NONE);
        assert!(!stage.control.has_dialog() && !stage.control.slide_editor().is_read_only());
        stage.execute(C::NewSlide);
        assert_eq!(stage.control.protection(), None);
    });
}

#[test]
fn issues_of_accessibility_are_fixed_in_their_pane() {
    run(|| {
        let stage = stage();
        let session = Rc::clone(&stage.session);
        session.edit(|editor| {
            editor.insert_picture(&Arc::from(PICTURE), "one", None).unwrap();
            editor.insert_picture(&Arc::from(PICTURE), "two", None).unwrap();
            editor.insert_table(2, 2, None, "").unwrap();
            editor.change_table_properties(|table| table.first_row = false);
        });
        let count = || session.read(|editor| editor.accessibility_issues().len());
        stage.execute(C::CheckAccessibility);
        // The two pictures, the table, and the slide without a title.
        assert_eq!(count(), 4);
        let lists = stage.all::<ListBox>();
        let list = lists.iter().find(|list| list.items().count() == 4).unwrap();
        list.set_selected_index(1);
        settle();
        assert_eq!(session.read(|editor| editor.selected()[0].shape.name.to_string()), "one");
        let box_of = |name: &str| {
            let boxes = stage.all::<TextBox>();
            let name = Some(name.to_owned());
            boxes.into_iter().find(|input| AutomationProperties::get_name(input) == name).unwrap()
        };
        box_of("Description").set_text(Some("A dot"));
        stage.press("Save Description");
        assert_eq!(count(), 3);
        // The next one is chosen.
        assert_eq!(session.read(|editor| editor.selected()[0].shape.name.to_string()), "two");
        assert_eq!(box_of("Description").text().unwrap_or_default(), "");
        stage.press("Mark as Decorative");
        assert!(session.read(|editor| editor.document().slide(0).shapes.iter().any(|shape| shape.is_decorative())));
        stage.press("Use First Row as Header");
        list.set_selected_index(0);
        settle();
        stage.press("Add Slide Title");
        stage.window.key_text_input("A title");
        settle();
        assert_eq!(count(), 0);
        stage.close();
    });
}

#[test]
fn what_is_personal_is_removed_and_pictures_get_smaller() {
    run(|| {
        let stage = stage();
        let session = Rc::clone(&stage.session);
        stage.execute(C::InspectDocument);
        stage.press("OK");
        session.edit(|editor| {
            editor.set_notes_text(0, "For me only");
            editor.insert_picture(&Arc::from(PICTURE), "one", None).unwrap()
        });
        settle();
        stage.execute(C::InspectDocument);
        stage.press("Remove");
        assert_eq!(session.read(|editor| editor.notes_text(0)), "");
        assert_eq!(stage.session.read(|editor| editor.document().slide(0).shapes.len()), 1);

        stage.execute(C::CompressPictures);
        stage.press("OK");
        assert!(stage.control.has_dialog(), "it says that the picture is small enough");
        stage.press("OK");
        stage.execute(C::SetTransparentColor);
        assert!(session.is_picking_color());
        session.finish_color(Some(ferroui_base::media::Color::from_rgb(1, 2, 3)));
        let effects = session.read(|editor| editor.selected()[0].shape.picture_fill().unwrap().blip.effects.clone());
        assert!(matches!(
            &effects[..],
            [ferroui_drawingml::picture::PictureEffect::ColorChange { from, .. }] if *from == DrawingColor::rgb(0x01_0203)
        ));
        stage.close();
    });
}

#[test]
fn new_shapes_look_like_the_default_one() {
    run(|| {
        let stage = stage();
        let id = stage.add("");
        let red = Fill::Solid(DrawingColor::rgb(0xFF_0000));
        stage.select(&[id]);
        stage.session.edit(|editor| editor.set_fill(&red));
        stage.execute(C::SetAsDefault);
        let canvas = stage.control.canvas();
        canvas.set_tool(EditorTool::Shape(PresetShape::from_name("ellipse").unwrap()));
        canvas.finish_shape(Point::new(300.0, 200.0), Point::new(400.0, 300.0));
        settle();
        let fill = stage.session.read(|editor| editor.selected()[0].shape.properties.fill.clone());
        assert_eq!(fill, Some(red));
        stage.close();
    });
}

#[test]
fn handouts_have_a_master_with_footers() {
    run(|| {
        let stage = stage();
        let picture = || stage.control.slide_list().panel().place_of(0);
        let before = picture();
        stage.execute(C::HandoutMasterView);
        assert_eq!(picture(), before, "the slides in the list keep their form");
        let status = || stage.control.status().unwrap();
        assert!(status().is_master() && status().is_checked(C::HandoutMasterView));
        stage.execute(C::HeaderFooter);
        let boxes = stage.all::<TextBox>();
        let header = boxes.iter().find(|input| AutomationProperties::get_name(input).as_deref() == Some("Header"));
        header.unwrap().set_text(Some("Course 7"));
        stage.press("Apply to All");
        let footers = stage.session.read(|editor| editor.paper_footers());
        assert_eq!((footers.header.as_deref(), footers.has_number), (Some("Course 7"), true));
        // From one master to the other, and back to the slide.
        stage.execute(C::NotesMasterView);
        stage.execute(C::CloseMaster);
        assert_eq!(stage.session.read(|editor| editor.view()), SheetRef::Slide(0));
        assert!(stage.session.read(|editor| editor.handout_page(1, Default::default())).is_some());
        stage.close();
    });
}

#[test]
fn a_shape_is_pasted_as_a_picture() {
    run(|| {
        let stage = stage();
        let id = stage.add("Words");
        stage.select(&[id]);
        stage.execute(C::Copy);
        stage.execute(C::PastePicture);
        stage.session.read(|editor| {
            let shape = &editor.selected()[0].shape;
            let bounds = shape.transform().unwrap().bounds;
            assert!(shape.picture_fill().is_some());
            // As large as the shape, with its line.
            assert!((pixels_to_emu(300.0)..pixels_to_emu(306.0)).contains(&bounds.width), "{bounds:?}");
        });
        stage.close();
    });
}

#[test]
fn effects_are_painted_on_what_is_clicked() {
    run(|| {
        let stage = stage();
        let one = stage.add("One");
        let two = stage.add("");
        stage.session.edit(|editor| editor.move_shapes(pixels_to_emu(400.0), 0));
        stage.select(&[one]);
        let status = || stage.control.status().unwrap();
        assert!(!status().is_enabled(C::AnimationPainter), "there is nothing to copy");
        stage.session.edit(|editor| editor.animate(Some(&Preset::all()[1]), None, false));
        settle();
        stage.execute(C::AnimationPainter);
        assert_eq!(status().tool, EditorTool::AnimationPainter { keeps: false });
        assert!(status().is_checked(C::AnimationPainter));
        let canvas = stage.control.canvas();
        let at = canvas.to_canvas(Point::new(650.0, 200.0));
        stage.click_window(canvas.translate_point(at, &stage.window).unwrap(), NONE);
        assert_eq!(canvas.tool(), EditorTool::Select);
        let targets = stage.session.read(|editor| {
            editor.timing().effects.iter().filter_map(|effect| effect.target.shape()).collect::<Vec<_>>()
        });
        assert_eq!(targets, [one, two]);
        stage.close();
    });
}

#[test]
fn a_group_comes_back_and_connectors_take_the_shortest_way() {
    run(|| {
        let stage = stage();
        let shapes = [stage.add("One"), stage.add("Two")];
        stage.select(&shapes);
        stage.execute(C::Group);
        stage.execute(C::Ungroup);
        let status = || stage.control.status().unwrap();
        stage.select(&shapes[..1]);
        assert!(status().is_enabled(C::Regroup) && !status().is_enabled(C::RerouteConnectors));
        stage.execute(C::Regroup);
        assert!(status().is_enabled(C::Ungroup) && !status().is_enabled(C::Regroup));
        stage.close();
    });
}

#[test]
fn an_album_is_made_from_pictures() {
    run(|| {
        let stage = stage();
        let pictures = ["One", "Two", "Three"].map(|name| (Arc::from(PICTURE), name.to_owned()));
        let slides = stage.slide_count();
        assert!(stage.control.ask_for_album(pictures.to_vec()));
        settle();
        stage.press("Move Down");
        stage.press("Move Down");
        stage.press("Remove");
        let list = stage.all::<ListBox>().into_iter().find(|list| list.item_count() == 2).unwrap();
        assert_eq!(list.selected_index(), 1);
        let layout = stage.all::<ComboBox>().into_iter().find(|choice| choice.item_count() == 4).unwrap();
        layout.set_selected_index(2);
        stage.press("Create");
        assert_eq!(stage.slide_count(), slides + 2);
        let names = stage.session.read(|editor| {
            let sheet = editor.document().slide(slides + 1);
            let pictures = sheet.shapes.iter().filter(|shape| shape.picture_fill().is_some());
            pictures.map(|shape| shape.name.to_string()).collect::<Vec<_>>()
        });
        assert_eq!(names, ["Two", "Three"]);
        stage.close();
    });
}

#[test]
fn changes_of_another_version_are_accepted_and_ignored() {
    run(|| {
        let stage = stage();
        let shapes = [stage.add("One"), stage.add("Two")];
        stage.execute(C::NewSlide);
        let save = || stage.session.read(|editor| editor.document().save().unwrap());
        let before = save();
        stage.session.edit(|editor| {
            editor.select_slides(&[0], 0);
            editor.select(Selection::shape(shapes[0]));
            editor.move_shapes(90_000, 0);
            editor.select(Selection::shape(shapes[1]));
            editor.delete();
            editor.select_slides(&[1], 1);
            editor.toggle_slides_hidden();
        });
        let other = Presentation::open(save()).unwrap();
        stage.session.open(Presentation::open(before).unwrap(), None);
        stage.execute(C::Compare);
        assert_eq!(stage.control.pane(), Some(EditorPane::Compare));
        stage.control.compare_with("Other.pptx", other.clone());
        settle();
        let count = || stage.session.read(|editor| editor.differences(&other).len());
        let rows = |count: i32| stage.all::<ListBox>().into_iter().find(|list| list.item_count() == count);
        assert_eq!(count(), 3);
        let list = rows(3).expect("the list of the changes");
        list.set_selected_index(0);
        settle();
        assert_eq!(stage.session.read(|editor| editor.selection().shapes.clone()), [shapes[0]]);
        let is_picture = |tile: &Ref<TileView>| tile.is_effectively_visible() && tile.bounds().height == 135.0;
        assert!(stage.all::<TileView>().iter().any(is_picture), "the slide as it is there");
        stage.press("Accept");
        assert_eq!((count(), list.item_count()), (2, 2));
        assert_eq!(stage.session.read(|editor| editor.selection().shapes.clone()), [shapes[1]], "the next one");
        stage.press("Ignore");
        assert_eq!((count(), list.item_count()), (2, 1));
        stage.press("Accept All");
        assert_eq!((count(), list.item_count()), (1, 0));
        assert!(stage.session.read(|editor| editor.sheet().is_hidden()));
        stage.close();
    });
}

#[test]
fn a_film_is_made_while_the_editor_goes_on() {
    run(|| {
        let stage = stage();
        stage.execute(C::NewSlide);
        stage.execute(C::ExportGif);
        let times = stage.all::<NumericUpDown>();
        assert_eq!(times.len(), 3, "from, to, and the time for a slide");
        stage.control.close_dialog();
        let made = Rc::new(RefCell::new(None));
        let begin = |rate: f64| {
            let (control, session, made) = (stage.control.clone(), Rc::clone(&stage.session), Rc::clone(&made));
            let mut options = FilmExport::new(FilmFormat::Gif);
            (options.height, options.film.slide_time, options.film.frame_rate) = (90, 400.0, rate);
            made.replace(None);
            Dispatcher::ui_thread().spawn_local(async move {
                let film = control.make_film("Film", &session, options).await.unwrap();
                made.replace(Some(film.map(|film| film.len())));
            });
        };
        begin(10.0);
        settle();
        assert!(!stage.control.has_dialog());
        assert!(made.borrow().flatten().is_some_and(|length| length > 100));
        // It ends when the card goes away.
        begin(10.0);
        Dispatcher::ui_thread().run_jobs(Some(DispatcherPriority::INPUT));
        assert!(stage.control.has_dialog() && made.borrow().is_none());
        assert!(!stage.all::<ProgressBar>().is_empty());
        stage.control.close_dialog();
        settle();
        assert_eq!(*made.borrow(), Some(None));
        stage.close();
    });
}

#[test]
fn a_slide_is_seen_without_its_colors() {
    run(|| {
        let stage = stage();
        let shape = stage.add("Words");
        stage.select(&[shape]);
        let colors = || stage.control.canvas().laid().map(|sheet| sheet.options.colors);
        assert_eq!(colors(), Some(SheetColors::Own));
        assert!(stage.control.status().unwrap().is_checked(C::ColorView));
        stage.execute(C::GrayscaleView);
        assert_eq!(colors(), Some(SheetColors::Grayscale));
        assert!(stage.control.status().unwrap().is_checked(C::GrayscaleView));
        // What is changed is the same document, and it is seen at once.
        stage.session.edit(|editor| editor.set_tones(ferroui_drawingml::properties::BlackWhiteMode::Hidden));
        settle();
        let sheet = stage.control.canvas().laid().unwrap();
        assert!(stage.session.renderer().scene(sheet.shape(shape).unwrap()).is_empty());
        let own = stage.session.laid_at(SheetRef::Slide(0)).unwrap();
        assert!(!stage.session.renderer().scene(own.shape(shape).unwrap()).is_empty());
        stage.execute(C::BlackAndWhiteView);
        assert_eq!(colors(), Some(SheetColors::BlackAndWhite));
        stage.execute(C::ColorView);
        assert_eq!(colors(), Some(SheetColors::Own));
        stage.close();
    });
}

#[test]
fn slides_are_made_from_an_outline() {
    run(|| {
        let stage = stage();
        assert!(stage.control.insert_outline("Empty.txt", b" ").unwrap_err().contains("Empty.txt"));
        stage.control.insert_outline("Plan.txt", b"Plan\n\tFirst\n\tSecond\nEnd").unwrap();
        settle();
        assert_eq!(stage.control.status().unwrap().slide_count, 3);
        assert_eq!(stage.session.read(|editor| editor.outline(1)[1].text.clone()), "First\nSecond");
        stage.execute(C::Undo);
        assert_eq!(stage.control.status().unwrap().slide_count, 1);
        stage.close();
    });
}

#[test]
fn an_object_of_another_program_has_its_file() {
    run(|| {
        let stage = stage();
        let is_on = |command| stage.control.status().unwrap().is_enabled(command);
        assert!(is_on(C::InsertObject) && !is_on(C::SaveObject) && !is_on(C::ReplaceObject));
        let file = ObjectFile::new("Notes.txt", b"Some text".to_vec());
        stage.session.edit(|editor| editor.insert_object(&file, None, None)).unwrap();
        settle();
        assert!(is_on(C::SaveObject) && is_on(C::ReplaceObject));
        let has = |command: C| {
            stage.control.canvas_menu().iter().any(|entry| matches!(entry, Entry::Command(known) if *known == command))
        };
        assert!(has(C::SaveObject) && has(C::ReplaceObject));
        // It is kept when it is copied to another slide.
        stage.execute(C::Copy);
        stage.execute(C::NewSlide);
        stage.execute(C::Paste);
        assert_eq!(stage.session.read(|editor| editor.object_file()), Some(file));
        stage.close();
    });
}

/// The size of a shape, in pixels.
fn size_of(stage: &Stage<PresentationEditor>, shape: u32) -> (f64, f64) {
    let bounds = stage.session.read(|editor| editor.sheet().shape(shape).unwrap().transform().unwrap().bounds);
    (emu_to_pixels(bounds.width), emu_to_pixels(bounds.height))
}

/// How many pixels of the slide are not white.
fn ink(stage: &Stage<PresentationEditor>) -> usize {
    let (.., data) = crate::export::pixels_of(&stage.session).unwrap();
    data.as_chunks::<4>().0.iter().filter(|pixel| **pixel != [255; 4]).count()
}

#[test]
fn the_cells_of_a_workbook_are_edited_under_the_slide() {
    run(|| {
        let stage = stage();
        stage.execute(C::InsertSpreadsheet);
        let object = stage.session.read(|editor| editor.selection().single()).unwrap();
        let about = stage.session.read(|editor| editor.object()).unwrap();
        assert_eq!(
            (about.program.as_str(), about.extension.as_str(), about.is_icon),
            ("Excel.Sheet.12", "xlsx", false)
        );
        let editor = stage.control.object_editor().unwrap();
        let cells = stage.all::<SpreadsheetEditor>().pop().unwrap();
        assert!(cells.is_effectively_visible() && cells.bounds().height > 100.0 && cells.is_keyboard_focus_within());
        assert!(!stage.control.notes_box().is_effectively_visible());
        let (empty, lines) = (size_of(&stage, object), ink(&stage));
        assert!(empty.0 > 200.0 && empty.1 > 100.0 && lines > 1_000, "{empty:?} {lines}");

        // What is typed is in the file and in the picture.
        let sheet = cells.session().unwrap();
        let select = |range: &str| {
            let range: RangeRef = range.parse().unwrap();
            sheet.select(&[range], range.start);
            settle();
        };
        let put = |cell: &str, text: &str| {
            select(cell);
            stage.window.key_text_input(text);
            stage.key(Key::Enter, NONE);
            settle();
        };
        let value = |cell: &str| {
            let file = stage.session.read(|editor| editor.object_file()).unwrap();
            let (workbook, _) = ferroui_spreadsheet_xlsx::read(file.data.clone()).unwrap();
            let cell: RangeRef = cell.parse().unwrap();
            workbook.sheet_at(0).unwrap().cells.value(cell.start)
        };
        put("G12", "88888");
        assert_eq!(value("G12"), CellValue::Number(88_888.0));
        let grown = size_of(&stage, object);
        assert!(grown.0 > empty.0 && grown.1 > empty.1, "{empty:?} {grown:?}");
        let before = ink(&stage);
        assert!(before > lines);
        put("A1", "88888");
        assert!(ink(&stage) > before && size_of(&stage, object) == grown);

        // The object shows the cells that are chosen, and the file says which they are.
        select("A1:B3");
        stage.press("Show Selected Cells");
        settle();
        let small = size_of(&stage, object);
        assert!(small.0 < empty.0 && small.1 < empty.1, "{small:?}");
        let file = stage.session.read(|editor| editor.object_file()).unwrap();
        let package = ferroui_openxml::Package::open(file.data.clone()).unwrap();
        let root = package.part(&package.main_document().unwrap()).unwrap().element().unwrap();
        assert_eq!(root.child_local("oleSize").and_then(|shown| shown.attr("ref")), Some("A1:B3"));
        put("C3", "5");
        assert_eq!((size_of(&stage, object), value("C3")), (small, CellValue::Number(5.0)));

        // The lines between the cells are seen where the worksheet has them.
        let with_lines = ink(&stage);
        sheet.change_view(|view| view.show_grid_lines = false);
        settle();
        assert!(ink(&stage) < with_lines);

        // The file is saved with the presentation.
        let saves = Rc::new(Cell::new(0));
        let count = Rc::clone(&saves);
        let request = stage.control.command_requested(move |request| {
            if request.command == C::Save {
                count.set(count.get() + 1);
                request.handle();
            }
        });
        cells.focus_cells();
        stage.key(Key::S, CONTROL);
        assert_eq!(saves.get(), 1);
        drop(request);

        // All of it is one step, which the cells follow.
        stage.execute(C::Undo);
        assert_eq!(size_of(&stage, object), empty);
        assert_eq!(value("A1"), CellValue::Empty);
        assert!(sheet.read_workbook(|workbook| workbook.sheet_at(0).unwrap().cells.used_range()).is_none());
        stage.execute(C::Redo);
        assert_eq!((size_of(&stage, object), value("A1")), (small, CellValue::Number(88_888.0)));
        assert!(Rc::ptr_eq(&editor, &stage.control.object_editor().unwrap()));

        // A change just before another slide is shown is not lost.
        sheet.edit("Clear", None, |workbook| {
            let active = workbook.active_sheet;
            workbook.sheet_mut(active).unwrap().cells.clear_contents("A1".parse().unwrap());
            Ok(())
        });
        stage.session.edit(|editor| editor.new_slide(None));
        settle();
        assert!(stage.control.object_editor().is_none() && stage.control.notes_box().is_effectively_visible());
        stage.session.edit(|editor| {
            editor.set_view(SheetRef::Slide(0));
            editor.select(Selection::shape(object));
        });
        settle();
        assert_eq!((value("A1"), value("C3")), (CellValue::Empty, CellValue::Number(5.0)));
        assert!(stage.control.canvas_menu().iter().any(|entry| matches!(entry, Entry::Command(C::EditObject))));
        stage.execute(C::EditObject);
        assert!(stage.control.object_editor().is_some());
        // The next version begins with the same cells.
        assert_eq!(size_of(&stage, object), small);
        stage.close();
    });
}

#[test]
fn the_slides_of_an_object_are_edited_under_the_slide() {
    run(|| {
        let stage = stage();
        let file = ObjectFile::new("Show.pptx", Presentation::new().save().unwrap());
        let object = stage.session.edit(|editor| editor.insert_object(&file, None, None)).unwrap();
        settle();
        let (size, before) = (size_of(&stage, object), ink(&stage));
        stage.execute(C::EditObject);
        let inner = stage.all::<PresentationEditor>().into_iter().find(|editor| *editor != stage.control).unwrap();
        assert!(inner.is_effectively_visible() && inner.bounds().height > 200.0);
        assert!(inner.canvas().is_keyboard_focus_within() && !stage.control.canvas().is_keyboard_focus_within());
        let session = inner.session().unwrap();
        let shape = Shape::drawn(
            Geometry::preset(PresetShape::from_name("rect").unwrap()),
            EmuRect::new(0, 0, EMU_PER_INCH * 5, EMU_PER_INCH * 5),
        );
        session.edit(|editor| editor.insert_shape("Insert Shape", shape, "Rectangle"));
        settle();
        assert!(ink(&stage) > before + 1_000);
        assert_eq!(size_of(&stage, object), size);
        let inside = || {
            let file = stage.session.read(|editor| editor.object_file()).unwrap();
            let document = Presentation::open(file.data).unwrap();
            (file.name, document.slide_count(), document.slide(0).shapes.len())
        };
        let start = Presentation::new().slide(0).shapes.len();
        assert_eq!(inside(), ("Show.pptx".to_owned(), 1, start + 1));
        // The keys are for the slides with the focus.
        stage.key(Key::M, CONTROL);
        settle();
        assert_eq!((stage.slide_count(), inside().1), (1, 2));
        stage.key(Key::Z, CONTROL);
        stage.key(Key::Z, CONTROL);
        settle();
        assert_eq!(inside(), ("Show.pptx".to_owned(), 1, start));
        // Where they have nothing to do, they do not go to the slide with the object.
        let keys = Rc::new(Cell::new(0));
        let count = Rc::clone(&keys);
        stage.window.add_handler(InputElement::key_down_event(), move |_, e| {
            if !e.handled() && C::for_keys(e).is_some() {
                count.set(count.get() + 1);
            }
        });
        session.edit(|editor| editor.select(Selection::default()));
        stage.key(Key::Delete, NONE);
        stage.key(Key::Z, CONTROL);
        settle();
        assert_eq!((keys.get(), stage.session.read(|editor| editor.sheet().shapes.len())), (0, 1));
        stage.control.canvas().focus();
        stage.execute(C::Undo);
        assert_eq!(stage.session.read(|editor| editor.object_file()), Some(file));
        assert!(stage.control.object_editor().is_some());

        // Nothing can be changed in a presentation that is locked, nor a file that nobody knows.
        stage.select(&[]);
        assert!(stage.control.object_editor().is_none());
        stage.select(&[object]);
        stage.control.set_is_read_only(true);
        assert!(!stage.control.execute(C::EditObject));
        stage.control.set_is_read_only(false);
        let text = ObjectFile::new("Notes.txt", b"Some text".to_vec());
        stage.session.edit(|editor| editor.insert_object(&text, None, None)).unwrap();
        settle();
        assert!(!stage.control.execute(C::EditObject));
        stage.close();
    });
}

/// Edits texts.
struct Notes {
    input: Ref<TextBox>,
}

impl ObjectEditor for Notes {
    fn control(&self) -> Ref<Control> {
        self.input.clone().upcast()
    }

    fn open(&self, file: &ObjectFile) -> bool {
        self.input.set_text(Some(&String::from_utf8_lossy(&file.data)));
        true
    }

    fn file(&self) -> Option<ObjectFile> {
        Some(ObjectFile::new("Notes.txt", self.input.text().unwrap_or_default().as_bytes().to_vec()))
    }

    fn picture(&self) -> Option<ObjectPicture> {
        None
    }

    fn focus(&self) {
        self.input.focus();
    }
}

#[test]
fn an_application_adds_an_editor_for_other_files() {
    run(|| {
        let stage = stage();
        stage.control.add_object_editor(&["TXT"], |host, file| {
            let notes = Rc::new(Notes { input: TextBox::new() });
            notes.open(file);
            let host = host.clone();
            notes.input.text_changed(move |_, _| host.changed());
            Some(notes)
        });
        let file = ObjectFile::new("Notes.txt", b"One".to_vec());
        stage.session.edit(|editor| editor.insert_object(&file, None, None)).unwrap();
        settle();
        let before = ink(&stage);
        stage.execute(C::EditObject);
        let input = stage.all::<TextBox>().into_iter().find(|input| input.is_focused()).unwrap();
        input.set_text(Some("Other"));
        // A command writes what was changed first.
        stage.execute(C::ShowRulers);
        let text = || stage.session.read(|editor| editor.object_file()).unwrap().data;
        assert_eq!(*text(), *b"Other");
        assert!(ink(&stage) == before && stage.session.read(|editor| editor.object()).unwrap().is_icon);
        stage.execute(C::Undo);
        assert_eq!((&*text(), input.text().as_deref()), (&b"One"[..], Some("One")));
        stage.close();
    });
}

#[test]
fn sounds_are_chosen_for_transitions_and_effects() {
    use crate::flyouts::EditorFlyout as F;
    use ferroui_presentation::timing::AfterAnimation;
    use ferroui_presentation::transition::TransitionSound;
    run(|| {
        let stage = stage();
        let id = stage.add("Two words");
        let take = |name: &str| {
            let menu = stage.control.flyout_menu(F::TransitionSound).unwrap();
            let entry = menu.into_iter().find_map(|entry| match entry {
                Entry::Other(own, _, run) if own == name => Some(run),
                _ => None,
            });
            entry.unwrap_or_else(|| panic!("no {name}"))(&stage.control);
            settle();
        };
        let marked = || {
            let menu = stage.control.flyout_menu(F::TransitionSound).unwrap();
            let marked = menu.into_iter().filter_map(|entry| match entry {
                Entry::Other(name, true, _) => Some(name),
                _ => None,
            });
            marked.collect::<Vec<_>>()
        };
        assert_eq!(marked(), ["[No Sound]"]);
        take("Chime");
        take("Loop Until Next Sound");
        assert_eq!(marked(), ["Chime", "Loop Until Next Sound"]);
        // All slides have it, and each one by a name of its own.
        stage.execute(C::NewSlide);
        stage.session.edit(|editor| editor.set_view(SheetRef::Slide(0)));
        stage.execute(C::TransitionToAll);
        stage.session.edit(|editor| editor.set_view(SheetRef::Slide(1)));
        settle();
        assert_eq!(marked(), ["Chime", "Loop Until Next Sound"]);
        take("[Stop Previous Sound]");
        assert_eq!(marked(), ["[Stop Previous Sound]"]);
        take("[No Sound]");
        assert_eq!(marked(), ["[No Sound]"]);

        stage.session.edit(|editor| editor.set_view(SheetRef::Slide(0)));
        stage.select(&[id]);
        let fade = Preset::all().iter().find(|preset| preset.name == "Fade").unwrap();
        stage.session.edit(|editor| editor.animate(Some(fade), None, true));
        stage.execute(C::AnimationPane);
        // The sounds, what comes after the effect, and how the text comes.
        let choose = |count: usize, choice: i32| {
            let all = stage.all::<ComboBox>().into_iter();
            let choices = all.filter(|choices| choices.is_effectively_visible() && choices.items().count() == count);
            choices.last().unwrap_or_else(|| panic!("no list of {count}")).set_selected_index(choice);
            settle();
        };
        let (sounds, after, text) = (21, 4, 3);
        let effect = || stage.session.read(|editor| editor.timing().effects[0].clone());
        choose(sounds, 2);
        assert!(matches!(effect().sound, Some(TransitionSound::Play { name, .. }) if name == "applause.wav"));
        choose(after, 1);
        assert!(matches!(effect().after_animation(), AfterAnimation::Color(_)));
        choose(after, 2);
        assert_eq!(effect().after_animation(), AfterAnimation::HideAtClick);
        choose(text, 2);
        assert!(effect().iterate.is_some_and(|iterate| iterate.by_letter));
        assert!(stage.all::<NumericUpDown>().iter().any(|number| {
            number.is_effectively_visible() && number.value().is_some_and(|value| value.to_string().starts_with("10"))
        }));
        choose(text, 0);
        assert_eq!(effect().iterate, None);
        stage.close();
    });
}

/// A file of PowerPoint 97 with the password "secret", made by the tests of the presentation crate.
const OLD_FILE: &[u8] = include_bytes!("testdata/old.ppt");

#[test]
fn an_old_file_is_opened_and_saved_in_the_format_of_today() {
    run(|| {
        let folder = std::env::temp_dir().join(format!("presentation-old-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("old.ppt");
        std::fs::write(&path, OLD_FILE).unwrap();
        let stage = stage();
        assert!(stage.control.open_path(&path) && stage.control.has_dialog());
        stage.window.key_text_input("other");
        stage.key(Key::Enter, NONE);
        assert!(stage.control.has_dialog(), "another password does not open it");
        stage.control.accept_dialog();
        stage.key(Key::Escape, NONE);
        assert!(stage.control.open_path(&path));
        stage.window.key_text_input("secret");
        stage.key(Key::Enter, NONE);
        assert!(!stage.control.has_dialog());
        let title = || stage.session.document().slide(0).title();
        assert_eq!(title().as_deref(), Some("Old title"));
        // It keeps its password, and the old file is never written.
        assert_eq!(stage.session.document().password(), Some("secret"));
        stage.add("New");
        let saved = stage.session.document().save().unwrap();
        assert!(Presentation::needs_password(&saved) && !Presentation::is_old_file(&saved));
        // Saving asks for a place, as the name is that of the old format.
        stage.control.execute(C::Save);
        settle();
        assert_eq!(std::fs::read(&path).unwrap(), OLD_FILE);
        std::fs::remove_dir_all(&folder).unwrap();
        stage.close();
    });
}

#[test]
fn bookmarks_are_set_and_effects_wait_for_them() {
    use crate::flyouts::EditorFlyout as F;
    use ferroui_presentation::edit::EffectTrigger;
    run(|| {
        let stage = stage();
        let text = stage.add("Two words");
        stage.session.edit(|editor| editor.insert_media(&crate::tests::video(), "Video", None));
        let video = stage.session.read(|editor| editor.selection().single().unwrap());
        // It does not play, so the time is asked for; a second one needs a time of its own.
        for (time, name) in [(0.0, "Start"), (1.0, "")] {
            stage.execute(C::AddBookmark);
            assert!(stage.control.has_dialog());
            let input = stage.all::<TextBox>().into_iter().last().unwrap();
            input.set_text(Some(name));
            stage.control.accept_dialog();
            settle();
            assert!(!stage.control.has_dialog());
            let last = stage.session.read(|editor| editor.media_bookmarks()).pop().unwrap();
            assert_eq!(last.time, time * 1_000.0);
        }
        let names = || {
            let bookmarks = stage.session.read(|editor| editor.media_bookmarks());
            bookmarks.into_iter().map(|bookmark| bookmark.name).collect::<Vec<_>>()
        };
        assert_eq!(names(), ["Start", "Bookmark 1"]);

        stage.select(&[text]);
        stage.session.edit(|editor| editor.animate(Some(&Preset::all()[1]), None, false));
        settle();
        let find = |flyout: F, menu: Option<&str>, name: &str| {
            let mut entries = stage.control.flyout_menu(flyout).unwrap();
            if let Some(menu) = menu {
                let inner = entries.into_iter().find_map(|entry| match entry {
                    Entry::Menu(own, entries) if own == menu => Some(entries),
                    _ => None,
                });
                entries = inner.unwrap();
            }
            let entry = entries.into_iter().find_map(|entry| match entry {
                Entry::Other(own, _, run) if own == name => Some(run),
                _ => None,
            });
            entry.unwrap_or_else(|| panic!("no {name}"))(&stage.control);
            settle();
        };
        find(F::AnimationTrigger, Some("On Bookmark"), "Video: Start");
        let trigger = || stage.session.read(|editor| editor.effect_trigger());
        assert_eq!(trigger(), Some(EffectTrigger { shape: video, bookmark: Some("Start".to_owned()) }));
        stage.control.show_pane(Some(EditorPane::Animation));
        settle();
        let texts: Vec<String> = stage.all::<TextBlock>().iter().filter_map(|text| text.text()).collect();
        assert!(texts.iter().any(|text| text.ends_with(", at the bookmark Start of Video")), "{texts:?}");
        stage.control.show_pane(None);
        // Without the bookmark, the effect comes in the order of the slide.
        stage.select(&[video]);
        find(F::RemoveBookmark, None, "Start (00:00.00)");
        assert_eq!(names(), ["Bookmark 1"]);
        stage.select(&[text]);
        assert_eq!(trigger(), None);
        stage.close();
    });
}

#[test]
fn what_is_typed_into_a_cell_is_not_lost() {
    run(|| {
        let stage = stage();
        let cell: RangeRef = "B2".parse().unwrap();
        let leave = |how: usize| match how {
            0 => stage.press("✕"),
            1 => drop(stage.control.execute(C::Copy)),
            2 => stage.click_window(Point::new(300.0, 30.0), NONE),
            3 => stage.session.edit(|editor| editor.select(Selection::default())),
            _ => stage.session.edit(|editor| editor.set_view(SheetRef::Slide(1))),
        };
        stage.execute(C::NewSlide);
        for how in 0..5 {
            stage.session.edit(|editor| editor.set_view(SheetRef::Slide(0)));
            stage.execute(C::InsertSpreadsheet);
            let object = stage.session.read(|editor| editor.selection().single()).unwrap();
            let cells = stage.all::<SpreadsheetEditor>().pop().unwrap();
            cells.session().unwrap().select(&[cell], cell.start);
            stage.window.key_text_input("77");
            settle();
            // A change before, which is written a moment later, does not end the typing.
            stage.control.object_changed();
            settle();
            assert!(cells.grid().edit_mode().is_some(), "{how}");
            leave(how);
            settle();
            let file = stage.session.read(|editor| {
                let sheet = editor.document().sheet(SheetRef::Slide(0)).unwrap();
                editor.document().object_file(&sheet, sheet.shape(object).unwrap()).unwrap()
            });
            let (workbook, _) = ferroui_spreadsheet_xlsx::read(file.data.clone()).unwrap();
            assert_eq!(workbook.sheet_at(0).unwrap().cells.value(cell.start), CellValue::Number(77.0), "{how}");
            assert_eq!(stage.control.object_editor().is_some(), how == 1, "{how}");
        }

        // The data of a chart.
        for how in 0..5 {
            stage.session.edit(|editor| editor.set_view(SheetRef::Slide(0)));
            let chart = stage.session.edit(|editor| editor.insert_chart(ChartKind::Column(Stacking::None))).unwrap();
            settle();
            stage.execute(C::EditChartData);
            let cells = stage.control.chart_data_editor().unwrap();
            cells.session().unwrap().select(&[cell], cell.start);
            stage.window.key_text_input("77");
            settle();
            assert!(cells.grid().edit_mode().is_some(), "{how}");
            leave(how);
            settle();
            // Without a selection the data stay open, and so does the cell.
            let stays = matches!(how, 2 | 3) && stage.control.chart_data_editor().is_some();
            if stays {
                stage.press("✕");
            }
            stage.session.edit(|editor| editor.set_view(SheetRef::Slide(0)));
            let value = stage.session.read(|editor| {
                let data = editor.chart_workbook(chart).unwrap();
                data.workbook.sheet_at(0).unwrap().cells.value(cell.start)
            });
            assert_eq!(value, CellValue::Number(77.0), "{how}");
            stage.control.execute(C::EditChartData);
            settle();
            if stage.control.chart_data_editor().is_some() {
                stage.press("✕");
            }
        }
        stage.close();
    });
}
