//! Tests of the whole application with the pointer and the keys of a window in memory.

use crate::{theme, Studio};
use ferroribbon::controls::RibbonBackstageItem;
use ferroui_base::input::{Key, MouseButton, PhysicalKey, RawInputModifiers};
use ferroui_base::threading::{CancellationToken, Dispatcher};
use ferroui_base::{Point, Ref};
use ferroui_controls::primitives::ToggleButton;
use ferroui_controls::{AppBuilder, Application, Control, TextBox};
use ferroui_controls_presentation::{EditorCommand, EditorFlyout, EditorView};
use ferroui_controls_visualbasic::MacroSecurity;
use ferroui_drawingml::geometry::PresetShape;
use ferroui_drawingml::table::BuiltInStyle;
use ferroui_openxml_charts::ChartKind;
use ferroui_openxml_diagram::LayoutKind;
use ferroui_platform_integration::headless::{
    FerroHeadlessPlatformExtensions, FerroHeadlessPlatformOptions, HeadlessUnitTestSession, HeadlessWindowExtensions,
};
use ferroui_platform_integration::{HarfBuzzApplicationExtensions, VelloApplicationExtensions};
use ferroui_presentation::edit::{MediaFile, Selection};
use ferroui_presentation::model::Presentation;
use ferroui_visualbasic_runtime::NoEnvironment;
use std::cell::Cell;
use std::rc::Rc;
use std::sync::{Arc, OnceLock};

#[track_caller]
fn run(test: impl FnOnce() + Send + 'static) {
    static SESSION: OnceLock<Arc<HeadlessUnitTestSession>> = OnceLock::new();
    let session = SESSION.get_or_init(|| {
        HeadlessUnitTestSession::start_new(|| {
            AppBuilder::configure::<Application>()
                .with(Rc::new(theme::font_options()))
                .use_vello()
                .use_harfbuzz()
                .use_headless(FerroHeadlessPlatformOptions { use_headless_drawing: false, ..Default::default() })
                .after_setup(|_| theme::install(&Application::current().unwrap()))
        })
    });
    session.dispatch(test, CancellationToken::none()).wait().expect("the test runs to its end");
}

fn settle() {
    Dispatcher::ui_thread().run_jobs(None);
}

const NONE: RawInputModifiers = RawInputModifiers::NONE;

struct Stage(Rc<Studio>);

impl std::ops::Deref for Stage {
    type Target = Studio;

    fn deref(&self) -> &Studio {
        &self.0
    }
}

impl Stage {
    fn new() -> Self {
        let studio = Studio::new();
        studio.window().show();
        settle();
        Self(studio)
    }

    fn click(&self, control: &Control) {
        let bounds = control.bounds();
        let middle = Point::new(bounds.width / 2.0, bounds.height / 2.0);
        let window = self.window();
        let at = control.translate_point(middle, window).expect("the control is in the window");
        window.mouse_move(at, NONE);
        window.mouse_down(at, MouseButton::Left, NONE);
        window.mouse_up(at, MouseButton::Left, NONE);
        settle();
    }

    fn key(&self, key: Key, modifiers: RawInputModifiers) {
        self.window().key_press(key, modifiers, PhysicalKey::None, None);
        self.window().key_release(key, modifiers, PhysicalKey::None, None);
        settle();
    }

    fn add_shape(&self) -> u32 {
        let id = self.session().edit(|editor| {
            let shape = PresetShape::from_name("rect").unwrap();
            let shape = ferroui_presentation::model::Shape::drawn(
                ferroui_drawingml::properties::Geometry::preset(shape),
                ferroui_drawingml::transform::EmuRect::new(914_400, 914_400, 1_828_800, 914_400),
            );
            let id = editor.insert_shape("Insert Shape", shape, "Rectangle").unwrap();
            editor.select(Selection::shape(id));
            id
        });
        settle();
        id
    }

    fn open_file_page(&self, page: &str) {
        self.ribbon().ribbon().set_is_backstage_open(true);
        settle();
        self.backstage().select(page);
        settle();
    }

    /// Closes the window, whatever is not saved.
    fn close(self) {
        self.session().open(Presentation::new(), None);
        self.window().close();
        settle();
    }
}

#[test]
fn a_click_on_a_button_formats_the_shape() {
    run(|| {
        let stage = Stage::new();
        stage.add_shape();
        let button = stage.ribbon().control_of(EditorCommand::Bold).unwrap();
        let toggle = button.cast::<ToggleButton>().unwrap();
        let is_bold = || toggle.is_checked() == Some(true);
        assert!(!is_bold());
        stage.ribbon().ribbon().select_tab_id("home");
        settle();
        stage.click(&button);
        assert!(is_bold());
        stage.key(Key::Z, RawInputModifiers::CONTROL);
        assert!(!is_bold(), "the key for undo also works after a click on the ribbon");
        stage.close();
    });
}

#[test]
fn what_is_selected_brings_its_tab() {
    run(|| {
        let stage = Stage::new();
        let has = |tab: &str| {
            stage
                .ribbon()
                .ribbon()
                .tabs()
                .iter()
                .flatten()
                .any(|known| known.id().as_deref() == Some(tab) && known.is_available())
        };
        assert!(!has("shape") && !has("tableDesign"));
        stage.add_shape();
        assert!(has("shape") && !has("tableDesign"));
        stage.session().edit(|editor| editor.insert_table(2, 2, None, BuiltInStyle::DEFAULT));
        settle();
        assert!(has("tableDesign"));
        stage.session().edit(|editor| editor.select(Selection::default()));
        settle();
        assert!(!has("shape") && !has("tableDesign"));
        stage.session().edit(|editor| editor.insert_chart(ChartKind::Pie));
        settle();
        assert!(has("chartDesign") && has("chartFormat") && !has("shape"));
        stage.session().edit(|editor| editor.insert_diagram(LayoutKind::BasicProcess, &[(0, "One"), (0, "Two")]));
        settle();
        assert!(has("diagramDesign") && has("shape") && !has("chartDesign"));
        let poster: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="96" height="96"/>"#;
        let sound = MediaFile {
            data: vec![0; 4].into(),
            extension: "mp3".into(),
            content_type: "audio/mpeg".into(),
            is_video: false,
            size: ferroui_base::Size::new(96.0, 96.0),
            poster: poster.into(),
        };
        stage.session().edit(|editor| editor.insert_media(&sound, "Music", None));
        settle();
        assert!(has("playback") && has("picture") && !has("diagramDesign"));
        assert!(!has("zoomFormat"));
        stage.editor().execute(EditorCommand::NewSlide);
        stage.session().edit(|editor| editor.insert_summary(&[0, 1]));
        settle();
        assert!(has("zoomFormat") && !has("playback"));
        stage.session().edit(|editor| editor.undo());
        stage.session().edit(|editor| editor.insert_media(&sound, "Music", None));
        settle();
        stage.editor().execute(EditorCommand::PlayInBackground);
        assert!(stage.editor().status().unwrap().is_checked(EditorCommand::PlayInBackground));
        // What an equation is built of is at hand when one is begun.
        stage.editor().execute(EditorCommand::InsertEquation);
        settle();
        let tab = stage.ribbon().ribbon().selected_tab().expect("a tab");
        assert_eq!(tab.id().as_deref(), Some("equation"));
        stage.editor().execute(EditorCommand::MasterView);
        settle();
        assert!(has("master") && !has("paper"));
        stage.editor().execute(EditorCommand::HandoutMasterView);
        settle();
        assert!(has("paper") && !has("master"));
        stage.close();
    });
}

#[test]
fn a_new_presentation_has_the_chosen_design() {
    run(|| {
        let stage = Stage::new();
        stage.open_file_page("New");
        let gallery = content_of(&stage, "New")
            .into_iter()
            .find_map(|visual| visual.cast::<ferroui_controls_office::TileGallery>())
            .expect("the designs are seen");
        assert!(gallery.count() > 8);
        gallery.pick(2);
        settle();
        let name = stage.session().read(|editor| editor.document().theme(0).name().to_owned());
        assert_eq!(name, ferroui_presentation::model::Design::all()[2].name);
        assert!(!stage.ribbon().ribbon().is_backstage_open());
        assert!(!stage.session().read(|editor| editor.is_modified()));
        stage.close();
    });
}

/// The visuals of a page of the File page, which is in a popup.
fn content_of(stage: &Stage, page: &str) -> Vec<Ref<ferroui_base::Visual>> {
    let backstage = stage.ribbon().ribbon().backstage().unwrap();
    let item: Ref<RibbonBackstageItem> =
        backstage.items().iter().flatten().find(|item| item.id().as_deref() == Some(page)).unwrap();
    let content = item.content().and_then(|content| Control::from_boxed(&content)).unwrap();
    std::iter::once(content.clone().upcast()).chain(content.get_visual_descendants()).collect()
}

#[test]
fn a_title_that_is_typed_is_one_step() {
    run(|| {
        let stage = Stage::new();
        stage.open_file_page("Info");
        let title = content_of(&stage, "Info").into_iter().find_map(|visual| visual.cast::<TextBox>()).unwrap();
        title.set_text(Some("A title"));
        stage.ribbon().ribbon().set_is_backstage_open(false);
        settle();
        let known = || stage.session().document().properties.title.clone();
        assert_eq!(known().as_deref(), Some("A title"));
        stage.session().edit(|editor| editor.undo());
        assert_ne!(known().as_deref(), Some("A title"));
        stage.close();
    });
}

#[test]
fn the_pages_that_are_printed_are_seen() {
    run(|| {
        let stage = Stage::new();
        stage.session().edit(|editor| (0..4).for_each(|_| assert!(editor.new_slide(None))));
        stage.open_file_page("Print");
        let visuals = content_of(&stage, "Print");
        let preview = visuals.iter().find_map(|visual| visual.cast::<ferroui_printing::PrintPreview>()).unwrap();
        settle();
        assert_eq!(preview.page_count(), 5);
        assert!(preview.print_ticket().page_orientation.is_landscape());
        let layout = visuals.iter().filter_map(|visual| visual.cast::<ferroui_controls::ComboBox>()).nth(1).unwrap();
        // Handouts with three slides.
        layout.set_selected_index(5);
        settle();
        assert_eq!(preview.page_count(), 2);
        assert!(!preview.print_ticket().page_orientation.is_landscape());
        stage.close();
    });
}

#[test]
fn files_are_remembered_for_the_next_time() {
    run(|| {
        let folder = std::env::temp_dir().join(format!("presentation-studio-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let (one, two, list) = (folder.join("one.pptx"), folder.join("two.pptx"), folder.join("settings/list.txt"));
        for path in [&one, &two] {
            std::fs::write(path, Presentation::new().save().unwrap()).unwrap();
        }
        let stage = Stage::new();
        stage.backstage().keep_recent_files(&list);
        for path in [&one, &two, &one] {
            assert!(stage.editor().open_path(path));
            settle();
        }
        assert_eq!(stage.backstage().recent_files(), [one.clone(), two.clone()]);
        stage.close();
        let stage = Stage::new();
        stage.backstage().keep_recent_files(&list);
        assert_eq!(stage.backstage().recent_files(), [one, two]);
        stage.close();
        std::fs::remove_dir_all(&folder).unwrap();
    });
}

#[test]
fn the_bar_at_the_bottom_shows_where_one_is() {
    run(|| {
        let stage = Stage::new();
        stage.session().edit(|editor| editor.new_slide(None));
        settle();
        assert_eq!(stage.status_bar().place(), "Slide 2 of 2");
        stage.editor().execute(EditorCommand::SorterView);
        settle();
        assert_eq!(stage.editor().view(), EditorView::Sorter);
        stage.close();
    });
}

/// A command that is nowhere cannot be found by anyone.
#[test]
fn every_command_can_be_found() {
    run(|| {
        let stage = Stage::new();
        // The menus have all their commands when something is selected.
        stage.add_shape();
        let in_menus = EditorFlyout::ALL.iter().flat_map(|flyout| stage.editor().flyout_commands(*flyout));
        let in_corners = crate::ribbon::tabs::TABS.iter().flat_map(|tab| tab.groups).filter_map(|group| group.more);
        let on_ribbon: Vec<EditorCommand> = stage.ribbon().commands().chain(in_menus).chain(in_corners).collect();
        let is_missing = |command: &&EditorCommand| !on_ribbon.contains(command) && !ELSEWHERE.contains(command);
        let missing: Vec<&str> = EditorCommand::ALL.iter().filter(is_missing).map(|command| command.name()).collect();
        assert!(missing.is_empty(), "{missing:?}");
        stage.close();
    });
}

/// Gives the presentation a module that may run.
fn write_macros(stage: &Stage, code: &str) {
    let macros = stage.macros().macros_of(stage.editor()).unwrap();
    macros.change_project(|project| {
        let name = project.add_macro_text(code);
        assert_eq!(name, "Module1");
    });
    macros.set_enabled(true);
    settle();
}

#[test]
fn macros_open_and_close_windows() {
    run(|| {
        let count = Rc::new(Cell::new(0));
        let prepared = Rc::clone(&count);
        let studio = Studio::with_macros(Rc::new(NoEnvironment), move |_| prepared.set(prepared.get() + 1));
        studio.window().show();
        settle();
        let stage = Stage(studio);
        let title = || stage.window().title().unwrap();
        assert_eq!(title(), "Presentation1 - Presentation Studio");
        write_macros(
            &stage,
            "Sub Main()
                Dim Pres As Presentation
                Set Pres = Presentations.Add
                Pres.Slides.AddSlide 1, Pres.SlideMaster.CustomLayouts(1)
                Application.Caption = \"Ours\"
            End Sub
            Sub Finish()
                Presentations(2).Close
                Presentations(1).Saved = msoTrue
                Application.Quit
            End Sub",
        );
        assert!(stage.macros().run("Main"));
        settle();
        let names = || stage.macros().documents().0.into_iter().map(|(name, _)| name).collect::<Vec<_>>();
        assert_eq!((count.get(), names()), (2, vec!["Presentation1".to_owned(), "Presentation2".to_owned()]));
        assert_eq!(title(), "Presentation1 - Ours");
        // The second window closes without a question, and the application too.
        assert!(stage.macros().run("Finish"));
        settle();
        assert!(names().is_empty() && !stage.window().is_visible());
    });
}

#[test]
fn a_window_asks_before_it_closes() {
    run(|| {
        let stage = Stage::new();
        stage.add_shape();
        stage.window().close();
        settle();
        assert!(stage.window().is_visible() && stage.editor().has_dialog());
        stage.key(Key::Escape, NONE);
        assert!(stage.window().is_visible() && !stage.editor().has_dialog());
        stage.session().edit(|editor| editor.mark_saved());
        stage.window().close();
        settle();
        assert!(!stage.window().is_visible());
    });
}

#[test]
fn the_setting_for_macros_is_kept() {
    run(|| {
        let folder = std::env::temp_dir().join(format!("presentation-studio-{}", std::process::id()));
        let path = folder.join("macro-security.txt");
        let first = Stage::new();
        first.keep_macro_security(&path);
        assert!(!path.exists());
        first.macros().set_security(MacroSecurity::Disabled);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "disabled");
        first.close();
        let second = Stage::new();
        second.keep_macro_security(&path);
        assert_eq!(second.macros().security(), MacroSecurity::Disabled);
        second.close();
        std::fs::remove_dir_all(&folder).unwrap();
    });
}

/// Commands of the File page, of the menus that buttons and the right button open, and of keys.
const ELSEWHERE: &[EditorCommand] = {
    use EditorCommand as C;
    &[
        C::NewPresentation,
        C::Open,
        C::SaveAs,
        C::ExportPdf,
        C::ExportPictures,
        C::ExportSvg,
        C::ExportOutline,
        C::ExportGif,
        C::SaveTheme,
        C::ExportVideo,
        C::ExportSelection,
        C::Print,
        C::EncryptWithPassword,
        C::ModifyPassword,
        C::InspectDocument,
        C::MarkAsFinal,
        C::EditAnyway,
        C::RecoverPresentations,
        C::PastePicture,
        C::EditObject,
        C::SaveObject,
        C::ReplaceObject,
        C::InsertSpreadsheet,
        C::SetAsDefault,
        C::Duplicate,
        C::Delete,
        C::FormatPainterLocked,
        C::AnimationPainterLocked,
        C::CopyFormat,
        C::PasteFormat,
        C::DeleteSlide,
        C::CopySlide,
        C::CutSlide,
        C::MoveSlideUp,
        C::MoveSlideDown,
        C::RemoveSectionWithSlides,
        C::EditChartTitle,
        C::EquationRowAbove,
        C::EquationRowBelow,
        C::EquationColumnLeft,
        C::EquationColumnRight,
        C::DeleteEquationRow,
        C::DeleteEquationColumn,
        C::MoveSectionUp,
        C::MoveSectionDown,
        C::FirstSlide,
        C::PreviousSlide,
        C::NextSlide,
        C::LastSlide,
        C::MoveParagraphUp,
        C::MoveParagraphDown,
        C::RemoveLink,
        C::OpenLink,
        C::HideShape,
        C::LockShape,
        C::ZoomIn,
        C::ZoomOut,
    ]
};
