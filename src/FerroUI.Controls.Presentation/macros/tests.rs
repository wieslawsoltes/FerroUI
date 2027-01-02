//! Macros that run in the editor, with what the user does and sees.

use super::{PresentationApplication, PresentationMacros};
use crate::tests::{run, session, settle, window_with, Stage, NONE, PICTURE};
use crate::{EditorCommand as C, PresentationEditor, PresentationSession, ShowTool};
use ferroui_base::input::Key;
use ferroui_base::interactivity::RoutedEventArgs;
use ferroui_base::{ObjectType, Ref, Visual};
use ferroui_controls::primitives::OverlayLayer;
use ferroui_controls::{Button, ComboBox, TextBlock, TextBox, Window};
use ferroui_controls_visualbasic::MacroSecurity;
use ferroui_presentation::edit::Selection;
use ferroui_presentation::model::{FileKind, Presentation, SheetRef};
use ferroui_presentation::show::LinkAction;
use ferroui_presentation_automation::Appearance;
use ferroui_visualbasic_project::{ProjectModule, VisualBasicProject};
use ferroui_visualbasic_runtime::{Environment, Fault, FileInfo, FileSystem, Outcome};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::path::Path;
use std::rc::Rc;

/// Files in the memory, by their paths, with the folders that macros made.
#[derive(Default)]
struct Files(RefCell<BTreeMap<String, Vec<u8>>>);

impl Files {
    fn names(&self) -> Vec<String> {
        self.0.borrow().keys().cloned().collect()
    }

    #[track_caller]
    fn get(&self, path: &str) -> Vec<u8> {
        self.0.borrow().get(path).cloned().unwrap_or_else(|| panic!("no {path} in {:?}", self.names()))
    }
}

impl FileSystem for Files {
    fn read(&self, path: &str) -> Outcome<Vec<u8>> {
        self.0.borrow().get(path).cloned().ok_or_else(|| Fault::error(53))
    }

    fn write(&self, path: &str, content: &[u8]) -> Outcome<()> {
        self.0.borrow_mut().insert(path.to_owned(), content.to_vec());
        Ok(())
    }

    fn info(&self, _path: &str) -> Outcome<FileInfo> {
        Err(Fault::error(53))
    }

    fn list(&self, _folder: &str) -> Outcome<Vec<FileInfo>> {
        Ok(Vec::new())
    }

    fn delete(&self, path: &str) -> Outcome<()> {
        self.0.borrow_mut().remove(path).map(drop).ok_or_else(|| Fault::error(53))
    }

    fn rename(&self, _from: &str, _to: &str) -> Outcome<()> {
        Err(Fault::error(70))
    }

    fn create_folder(&self, _path: &str) -> Outcome<()> {
        Ok(())
    }

    fn delete_folder(&self, _path: &str) -> Outcome<()> {
        Err(Fault::error(70))
    }

    fn change_folder(&self, _path: &str) -> Outcome<()> {
        Err(Fault::error(70))
    }

    fn current_folder(&self) -> String {
        "/decks".into()
    }

    fn separator(&self) -> char {
        '/'
    }
}

struct Computer(Rc<Files>);

impl Environment for Computer {
    fn files(&self) -> Option<Rc<dyn FileSystem>> {
        Some(self.0.clone())
    }
}

/// An application with a window for each presentation.
#[derive(Default)]
struct Application {
    windows: RefCell<Vec<Ref<Window>>>,
    caption: RefCell<Option<String>>,
    has_quit: Cell<bool>,
}

impl PresentationApplication for Application {
    fn create(&self) -> Option<Ref<PresentationEditor>> {
        let editor = PresentationEditor::new();
        self.windows.borrow_mut().push(window_with(editor.clone(), 800.0, 600.0));
        Some(editor)
    }

    fn is_trusted(&self, path: &Path) -> bool {
        path.starts_with("/trusted")
    }

    fn changed(&self, what: &Appearance) {
        self.caption.borrow_mut().clone_from(&what.caption);
    }

    fn quit(&self) {
        self.has_quit.set(true);
    }
}

/// An editor whose presentation has macros.
struct Macro {
    stage: Stage<PresentationEditor>,
    home: Rc<PresentationMacros>,
    files: Rc<Files>,
    application: Rc<Application>,
}

fn all_of<T: ObjectType>(root: &Visual) -> Vec<Ref<T>> {
    root.get_visual_descendants().filter_map(|visual| visual.cast::<T>()).collect()
}

/// A file with macros.
fn file(modules: Vec<ProjectModule>) -> Presentation {
    let mut project = VisualBasicProject::new("VBAProject");
    project.modules.extend(modules);
    let mut document = Presentation::new();
    document.set_macros(Some(project.to_binary().unwrap().into()));
    Presentation::open(document.save_as(FileKind::Presentation, true).unwrap()).unwrap()
}

/// An editor that opened a file whose macros wait for the user.
fn blocked(code: &str, class: &str) -> Macro {
    let (session, control) = (session(), PresentationEditor::new());
    control.set_session(Some(&session));
    let (files, application) = (Rc::<Files>::default(), Rc::<Application>::default());
    let home = PresentationMacros::new(application.clone(), Rc::new(Computer(files.clone())));
    home.add(&control);
    let window = window_with(control.clone(), 1200.0, 800.0);
    let mut modules = vec![ProjectModule::standard("Module1", code)];
    if !class.is_empty() {
        modules.push(ProjectModule::class("Events", class));
    }
    session.open(file(modules), Some(Path::new("/decks/own.pptm")));
    settle();
    Macro { stage: Stage { window, control, session }, home, files, application }
}

/// The same with macros that may run.
fn stage(code: &str) -> Macro {
    stage_with(code, "")
}

fn stage_with(code: &str, class: &str) -> Macro {
    let made = blocked(code, class);
    made.stage.control.execute(C::EnableMacros);
    settle();
    made
}

impl Macro {
    #[track_caller]
    fn run(&self, name: &str) {
        let macros = self.home.macros_of(&self.stage.control).unwrap();
        let problems = || macros.compilation().problems.iter().map(|own| format!("{own:?}")).collect::<Vec<_>>();
        assert!(self.home.run(name), "{name} does not run: {:?} {:?}", self.texts(), problems());
        settle();
    }

    fn texts(&self) -> Vec<String> {
        let layer = OverlayLayer::get_overlay_layer(&self.stage.window).unwrap();
        let texts = all_of::<TextBlock>(&layer);
        texts.iter().filter_map(|text| text.text()).map(|text| text.to_string()).collect()
    }

    fn says(&self, text: &str) -> bool {
        self.texts().iter().any(|own| own == text)
    }

    #[track_caller]
    fn press(&self, name: &str) {
        let has_name = |button: &Ref<Button>| {
            button.is_effectively_visible()
                && button.content().and_then(|content| content.downcast_ref::<String>().cloned()).as_deref()
                    == Some(name)
        };
        let button = all_of::<Button>(&self.stage.window).into_iter().rev().find(has_name);
        let button = button.unwrap_or_else(|| panic!("no button {name} in {:?}", self.texts()));
        button.raise_event(&RoutedEventArgs::with_event(Button::click_event()));
        settle();
    }

    fn document(&self) -> Presentation {
        self.stage.session.read(|editor| editor.document().clone())
    }

    fn title(&self) -> String {
        self.document().slide(0).title().unwrap_or_default()
    }

    fn close(self) {
        for window in self.application.windows.take() {
            window.close();
        }
        self.stage.close();
    }
}

#[test]
fn macros_of_a_file_wait_for_the_user() {
    run(|| {
        let made =
            blocked("Sub Main()\nActivePresentation.Slides(1).Shapes(1).TextFrame.TextRange = \"Done\"\nEnd Sub", "");
        let status = || made.stage.control.status().unwrap();
        assert!(status().can_run_macros && status().are_macros_blocked);
        assert!(made.home.is_blocked(&made.stage.control));
        let shown = |text: &str| {
            all_of::<TextBlock>(&made.stage.window)
                .iter()
                .any(|own| own.text().is_some_and(|own| &*own == text) && own.is_effectively_visible())
        };
        assert!(shown("SECURITY WARNING"));
        assert!(!made.home.run("Main"), "the macros are disabled");
        settle();
        assert!(made.texts().iter().any(|text| text.contains("macro")), "{:?}", made.texts());
        made.press("OK");
        assert_eq!(made.title(), "");
        // The button of the bar lets them run.
        made.press("Enable Content");
        assert!(!status().are_macros_blocked && !shown("SECURITY WARNING"));
        made.run("Main");
        assert_eq!(made.title(), "Done");
        // Another file waits again, one of a folder of the user does not.
        let open = |path: &str| {
            made.stage
                .session
                .open(file(vec![ProjectModule::standard("Module1", "Sub Main()\nEnd Sub")]), Some(Path::new(path)));
            settle();
            made.home.is_blocked(&made.stage.control)
        };
        assert!(open("/decks/other.pptm") && !open("/trusted/other.pptm"));
        made.home.set_security(MacroSecurity::Disabled);
        assert!(open("/decks/other.pptm") && !shown("SECURITY WARNING"));
        made.home.set_security(MacroSecurity::Enabled);
        assert!(!open("/decks/other.pptm"));
        // Without macros there is nothing to ask.
        made.home.set_security(MacroSecurity::Ask);
        made.stage.session.open(Presentation::new(), None);
        settle();
        assert!(!status().are_macros_blocked && status().can_run_macros);
        made.close();
    });
}

#[test]
fn a_macro_is_one_step_and_asks() {
    run(|| {
        let made = stage(
            "Sub Fill()
                Dim Slide As Slide, Name As String
                Set Slide = ActivePresentation.Slides.AddSlide(2, ActivePresentation.SlideMaster.CustomLayouts(7))
                Slide.Shapes.AddShape msoShapeOval, 100, 100, 200, 100
                If MsgBox(\"Go on?\", vbYesNo) = vbYes Then Name = InputBox(\"A name\")
                Slide.Shapes(1).TextFrame.TextRange.Text = Name
                ActiveWindow.View.GotoSlide 2
                Slide.Shapes(1).Select
            End Sub",
        );
        let count = || made.document().slide_count();
        let changes = Rc::new(Cell::new(0));
        let counted = changes.clone();
        let _changes =
            made.stage.session.changed(move |change| counted.set(counted.get() + usize::from(change.document)));
        made.run("Fill");
        assert!(made.says("Go on?"), "{:?}", made.texts());
        // What was done until the question is shown behind it, and told once.
        assert_eq!((count(), changes.get()), (2, 1));
        made.press("Yes");
        let layer = OverlayLayer::get_overlay_layer(&made.stage.window).unwrap();
        let input = all_of::<TextBox>(&layer).pop().unwrap();
        input.set_text(Some("Ann"));
        settle();
        made.press("OK");
        assert!(!made.home.is_running() && !made.says("A name"));
        let text = || made.document().slide(1).shapes[0].text.as_ref().map(|text| text.text());
        assert_eq!(text().as_deref(), Some("Ann"));
        assert_eq!(made.stage.session.read(|editor| (editor.slide(), editor.selection().shapes.len())), (Some(1), 1));
        assert!(made.stage.control.execute(C::Undo));
        assert_eq!(count(), 1, "all that a macro did is one step");
        assert!(made.stage.control.execute(C::Redo));
        assert_eq!(text().as_deref(), Some("Ann"));

        // The list of the macros runs them too.
        assert!(made.stage.control.execute(C::ShowMacros));
        settle();
        assert!(made.says("Fill") || made.texts().iter().any(|text| text.contains("Macro")), "{:?}", made.texts());
        made.stage.key(Key::Escape, NONE);
        made.close();
    });
}

#[test]
fn an_error_of_a_macro_is_told() {
    run(|| {
        let made = stage("Sub Main()\nActivePresentation.Slides(9).Delete\nEnd Sub");
        made.run("Main");
        assert!(made.home.is_running(), "it waits until the user read it");
        assert!(made.texts().iter().any(|text| text.contains("out of range")), "{:?}", made.texts());
        made.press("End");
        assert!(!made.home.is_running());
        made.close();
    });
}

#[test]
fn macros_are_saved_as_they_are_now() {
    run(|| {
        let made = stage("Sub Main()\nEnd Sub");
        let session = &made.stage.session;
        let before = made.document().macros().unwrap();
        assert!(!session.read(|editor| editor.is_modified()));
        // Nobody changed them: the file keeps its bytes.
        assert_eq!(session.document().macros(), Some(before.clone()));
        let macros = made.home.macros_of(&made.stage.control).unwrap();
        macros.change_project(|project| project.add_macro("Other"));
        settle();
        assert!(session.read(|editor| editor.is_modified()));
        let after = session.document();
        let data = after.macros().unwrap();
        assert!(data != before && after.has_macros());
        let project = VisualBasicProject::from_binary(&data).unwrap();
        assert!(project.modules.iter().any(|module| module.code.contains("Sub Other()")));
        // Undo takes back what was done with the slides, and no macros.
        session.edit(|editor| editor.new_slide(None));
        session.edit(|editor| editor.undo());
        assert_eq!(session.document().macros(), Some(data));
        made.close();
    });
}

#[test]
fn a_show_runs_macros() {
    run(|| {
        let made = stage_with(
            "Public Log As String
            Dim Own As New Events
            Sub Begin()
                Set Own.App = Application
                ActivePresentation.SlideShowSettings.Run
            End Sub
            Sub Clicked(Button As Shape)
                Log = Log & \"click \" & Button.Name & \";\"
                SlideShowWindows(1).View.GotoSlide 2
            End Sub
            Sub OnSlideShowPageChange(Window As SlideShowWindow)
                Log = Log & \"page \" & Window.View.CurrentShowPosition & \";\"
            End Sub
            Sub OnSlideShowTerminate()
                Log = Log & \"over \" & SlideShowWindows.Count
                ActivePresentation.Slides(1).Shapes(1).TextFrame.TextRange.Text = Log
            End Sub",
            "Public WithEvents App As Application
            Private Sub App_SlideShowBegin(ByVal Wn As SlideShowWindow)
                Log = Log & \"begin;\"
            End Sub
            Private Sub App_SlideShowNextSlide(ByVal Wn As SlideShowWindow)
                Log = Log & \"slide \" & Wn.View.Slide.SlideIndex & \";\"
            End Sub
            Private Sub App_SlideShowEnd(ByVal Pres As Presentation)
                Log = Log & \"end \" & Pres.Slides.Count & \";\"
            End Sub",
        );
        let shape = made.stage.session.edit(|editor| {
            editor.new_slide(None);
            editor.select_slides(&[0], 0);
            let shape = editor.document().slide(0).shapes[0].id;
            editor.select(Selection::shapes(vec![shape]));
            editor.set_link(Some(&LinkAction::Macro("Clicked".into())), None, false);
            shape
        });
        settle();
        let name = made.document().slide(0).shape(shape).unwrap().name.clone();
        made.run("Begin");
        let show = made.stage.control.show().expect("the show runs");
        assert_eq!(show.slide(), Some(0));
        show.act(|show, renderer| show.activate(renderer, shape));
        settle();
        assert_eq!(show.slide(), Some(1));
        show.set_tool(ShowTool::Arrow);
        show.end();
        settle();
        assert!(made.stage.control.show().is_none());
        let log = format!("begin;slide 1;page 1;click {name};slide 2;page 2;end 2;over 0");
        assert_eq!(made.title(), log);
        made.close();
    });
}

#[test]
fn macros_have_a_say_in_what_the_user_does() {
    run(|| {
        let made = stage_with(
            "Dim Own As New Events
            Sub Begin()
                Set Own.App = Application
            End Sub
            Sub Finish()
                ActivePresentation.Slides(1).Shapes(1).TextFrame.TextRange.Text = Own.Log
            End Sub",
            "Public WithEvents App As Application
            Public Log As String
            Private Sub App_PresentationNewSlide(ByVal Sld As Slide)
                Log = Log & \"new \" & Sld.SlideIndex & \";\"
            End Sub
            Private Sub App_WindowSelectionChange(ByVal Sel As Selection)
                Log = Log & \"selected \" & Sel.Type & \";\"
            End Sub
            Private Sub App_PresentationBeforeClose(ByVal Pres As Presentation, Cancel As Boolean)
                Cancel = (MsgBox(\"Close \" & Pres.Name & \"?\", vbYesNo) = vbNo)
            End Sub",
        );
        made.stage.session.edit(|editor| editor.new_slide(None));
        settle();
        made.run("Begin");
        // Slides that were there before are no news.
        made.stage.session.edit(|editor| {
            editor.select_slides(&[0], 0);
            editor.new_slide(None);
            let shape = editor.sheet().shapes[0].id;
            editor.select(Selection::shapes(vec![shape]));
        });
        settle();
        made.run("Finish");
        assert!(made.title().contains("new 2;") && made.title().contains("selected "), "{}", made.title());
        assert!(!made.title().contains("new 1") && !made.title().contains("new 3"), "{}", made.title());

        let left = Rc::new(Cell::new(0));
        let leave = || {
            let left = left.clone();
            made.stage.session.edit(|editor| editor.mark_saved());
            made.stage.control.leave(move || left.set(left.get() + 1));
            settle();
        };
        leave();
        assert!(made.says("Close own.pptm?"), "{:?}", made.texts());
        made.press("No");
        assert_eq!(left.get(), 0);
        leave();
        made.press("Yes");
        assert_eq!(left.get(), 1);
        made.close();
    });
}

#[test]
fn macros_read_and_write_files() {
    run(|| {
        let made = stage(
            "Sub WriteAll()
                Dim Pres As Presentation
                With ActivePresentation
                    .Slides(1).Shapes(1).TextFrame.TextRange.Text = \"Own\"
                    .Slides(1).Export \"one.png\", \"PNG\", 320, 180
                    .Slides(1).Export \"one.jpg\", \"JPG\"
                    .Slides(1).Shapes(1).Export \"shape.gif\", ppShapeFormatGIF
                    .SaveCopyAs \"copy.pptx\"
                    .SaveAs \"all.pdf\", ppSaveAsPDF
                    .SaveAs \"pictures.bmp\", ppSaveAsBMP
                    .SaveAs \"/other/named.pptm\", ppSaveAsOpenXMLPresentationMacroEnabled
                End With
                Set Pres = Presentations.Open(\"copy.pptx\", WithWindow:=msoFalse)
                Pres.Slides(1).Shapes(1).TextFrame.TextRange.Text = Pres.Name & Presentations.Count
                Pres.Save
                Pres.Close
                Set Pres = Presentations.Add
                Pres.Slides.AddSlide 1, Pres.SlideMaster.CustomLayouts(1)
                Pres.Slides(1).Shapes(1).TextFrame.TextRange.Text = ActivePresentation.Name & Windows.Count
                Application.Caption = \"Ours\"
            End Sub
            Sub Finish()
                Presentations(2).Saved = msoTrue
                Presentations(2).Close
                Application.Quit
            End Sub",
        );
        made.run("WriteAll");
        assert!(made.texts().is_empty(), "{:?}", made.texts());
        let names = made.files.names();
        for name in
            ["/decks/one.png", "/decks/one.jpg", "/decks/shape.gif", "/decks/all.pdf", "/decks/pictures/Slide1.BMP"]
        {
            assert!(names.iter().any(|own| own == name), "no {name} in {names:?}");
        }
        assert!(made.files.get("/decks/one.png").starts_with(&PICTURE[..8]));
        assert_eq!(&made.files.get("/decks/one.jpg")[..3], b"\xFF\xD8\xFF");
        assert!(made.files.get("/decks/shape.gif").starts_with(b"GIF89a"));
        let bitmap = made.files.get("/decks/pictures/Slide1.BMP");
        assert_eq!((&bitmap[..2], bitmap.len()), (b"BM".as_slice(), 54 + 1280 * 720 * 3));
        assert!(made.files.get("/decks/all.pdf").starts_with(b"%PDF"));
        // The presentation has the file now that it was saved to last, with its macros.
        assert_eq!(made.stage.session.path().as_deref(), Some(Path::new("/other/named.pptm")));
        assert!(!made.stage.session.read(|editor| editor.is_modified()));
        assert!(Presentation::open(made.files.get("/other/named.pptm")).unwrap().has_macros());
        let copy = Presentation::open(made.files.get("/decks/copy.pptx")).unwrap();
        assert_eq!((copy.slide(0).title().as_deref(), copy.has_macros()), (Some("copy.pptx2"), false));
        // The new one has a window.
        let editor = made.home.places.borrow().last().and_then(|place| place.editor.upgrade()).unwrap();
        let title = editor.session().unwrap().read(|editor| editor.document().slide(0).title());
        assert!(
            title.as_deref().is_some_and(|title| title.starts_with("Presentation") && title.ends_with('2')),
            "{title:?}"
        );
        assert_eq!(made.application.caption.borrow().as_deref(), Some("Ours"));
        made.run("Finish");
        assert!(made.application.has_quit.get());
        assert!(made.home.deck_of(&editor).is_none());
        assert_eq!(made.home.documents().0.len(), 1);
        made.close();
    });
}

#[test]
fn a_shape_gets_a_macro() {
    run(|| {
        let made =
            stage("Sub First()\nActiveWindow.Selection.ShapeRange(1).Name = \"Ran\"\nEnd Sub\nSub Second()\nEnd Sub");
        let session = &made.stage.session;
        let shape = session.read(|editor| editor.document().slide(0).shapes[0].id);
        session.edit(|editor| editor.select(Selection::shapes(vec![shape])));
        settle();
        assert!(made.stage.control.execute(C::InsertLink));
        settle();
        let has = |own: &Ref<ComboBox>, text: &str| {
            (0..own.item_count()).any(|at| {
                let item = own.items().view().get_at(at as usize);
                item.and_then(|item| item.downcast_ref::<String>().cloned()).as_deref() == Some(text)
            })
        };
        let boxes = made.stage.all::<ComboBox>();
        let place = boxes.iter().find(|own| has(own, "Run a macro")).expect("a place for macros");
        place.set_selected_index(place.item_count() - 1);
        settle();
        let names = made.stage.all::<ComboBox>();
        let names = names.iter().find(|own| has(own, "Second") && own.is_effectively_visible()).expect("the macros");
        names.set_selected_index(0);
        made.stage.control.accept_dialog();
        settle();
        let link = session.read(|editor| editor.link()).map(|(action, _)| action);
        assert_eq!(link, Some(LinkAction::Macro("First".into())));
        // It runs from the editor too.
        assert!(made.stage.control.execute(C::OpenLink));
        settle();
        let sheet = session.read(|editor| editor.laid_at(SheetRef::Slide(0))).unwrap();
        assert_eq!(sheet.shape(shape).unwrap().shape.name, "Ran");
        made.close();
    });
}

#[test]
fn an_editor_without_macros_is_let_go() {
    run(|| {
        let made = stage("Sub Main()\nEnd Sub");
        let weak = Rc::downgrade(&made.home);
        made.home.remove(&made.stage.control);
        assert!(made.stage.control.macros().is_none() && made.home.documents().0.is_empty());
        assert!(!made.stage.control.status().unwrap().can_run_macros);
        // Another session in its place is one without macros.
        made.stage.control.set_session(Some(&PresentationSession::new(Presentation::new())));
        settle();
        made.close();
        assert!(weak.upgrade().is_none(), "nothing keeps the macros");
    });
}

#[cfg(feature = "visual-basic-editor")]
mod visual_basic {
    use super::*;
    use ferroui_base::input::PhysicalKey;
    use ferroui_controls::TopLevel;
    use ferroui_controls_visualbasic::{VisualBasicCommand as V, VisualBasicEditor};
    use ferroui_platform_integration::headless::HeadlessWindowExtensions;

    fn window_of(editor: &Rc<VisualBasicEditor>) -> Ref<Window> {
        TopLevel::get_top_level(Some(&editor.control())).and_then(|top| top.cast::<Window>()).expect("it has a window")
    }

    fn write(editor: &Rc<VisualBasicEditor>, text: &str) {
        for character in text.chars() {
            window_of(editor).key_text_input(&character.to_string());
            settle();
        }
    }

    fn texts_of(editor: &Rc<VisualBasicEditor>) -> Vec<String> {
        let texts = all_of::<TextBlock>(&editor.control());
        texts.iter().filter_map(|text| text.text()).map(|text| text.to_string()).collect()
    }

    #[test]
    fn macros_are_written_in_the_editor() {
        run(|| {
            let made = blocked("", "");
            let (session, control) = (&made.stage.session, &made.stage.control);
            session.open(Presentation::new(), None);
            settle();
            assert!(control.status().unwrap().is_enabled(C::VisualBasic));
            assert!(control.execute(C::VisualBasic));
            settle();
            let editor = made.home.visual_basic();
            assert!(editor.is_shown());
            let name = format!("VBAProject ({})", made.home.name_of(control).unwrap());
            assert!(texts_of(&editor).contains(&name), "{name}: {:?}", texts_of(&editor));
            // To look at the project is no change of the presentation, which has no macros.
            assert!(!session.read(|editor| editor.is_modified()) && !session.document().has_macros());

            editor.execute(V::InsertModule);
            settle();
            write(&editor, "Sub Title()");
            window_of(&editor).key_press(Key::Enter, NONE, PhysicalKey::None, None);
            settle();
            write(&editor, "ActivePresentation.Slides(1).Shapes(1).TextFrame.TextRange = \"Written\"");
            editor.execute(V::Run);
            settle();
            assert_eq!(made.title(), "Written", "{:?}", texts_of(&editor));
            assert!(session.read(|editor| editor.is_modified()));

            // The file has the macro, and the editor shows the one of another file.
            let saved = Presentation::open(session.document().save_as(FileKind::Presentation, true).unwrap()).unwrap();
            let project = VisualBasicProject::from_binary(&saved.macros().expect("it was written")).unwrap();
            assert!(project.modules[0].code.contains("Sub Title()"), "{}", project.modules[0].code);
            assert!(project.references.iter().any(|own| format!("{own:?}").contains("PowerPoint")));
            session.open(file(vec![ProjectModule::standard("Other", "Sub Main()\nEnd Sub")]), None);
            settle();
            assert!(texts_of(&editor).iter().any(|own| own == "Other"), "{:?}", texts_of(&editor));
            made.close();
        });
    }

    #[test]
    fn errors_open_the_editor() {
        run(|| {
            let made = stage("Sub Fails()\nActivePresentation.Slides(9).Delete\nEnd Sub\n");
            made.run("Fails");
            assert!(made.home.place_for_editor().made().is_none());
            made.press("Debug");
            let editor = made.home.visual_basic();
            assert!(editor.is_shown() && made.home.runner().is_standing());
            editor.execute(V::Reset);
            settle();
            assert!(!made.home.runner().is_running());
            editor.hide();
            settle();

            // The button of the list shows the code of a macro.
            made.home.show_list();
            settle();
            made.press("Edit");
            assert!(editor.is_shown() && editor.is_enabled(V::InsertModule));
            made.close();
        });
    }

    #[test]
    fn an_error_in_a_show_opens_the_editor_that_stays() {
        run(|| {
            let made = stage("Sub Fails()\nActivePresentation.Slides(9).Delete\nEnd Sub\n");
            assert!(made.stage.control.execute(C::ShowFromStart));
            settle();
            made.home.run("Fails");
            settle();
            let desk = made.home.runner().desk().unwrap();
            let debug = all_of::<Button>(&desk).into_iter().find(|button| {
                button.content().and_then(|own| own.downcast_ref::<String>().cloned()).as_deref() == Some("Debug")
            });
            debug.expect("the box is above the show").raise_event(&RoutedEventArgs::with_event(Button::click_event()));
            settle();
            let editor = made.home.visual_basic();
            assert!(editor.is_shown() && made.home.runner().is_standing());
            editor.execute(V::Reset);
            made.stage.control.show().unwrap().end();
            settle();
            assert!(editor.is_shown() && !made.home.runner().is_running());
            made.close();
        });
    }
}
