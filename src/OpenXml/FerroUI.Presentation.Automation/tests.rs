//! Macros that run with the object model.

use crate::{MemoryDeck, MemoryHost, PowerPoint};
use ferroui_platform_core::FerroLocator;
use ferroui_presentation::model::Presentation;
use ferroui_presentation::render::SlideRenderer;
use ferroui_render::Renderer;
use ferroui_rendering_contracts::platform::{IFontManagerImpl, IPlatformRenderInterface, ITextShaperImpl};
use ferroui_visualbasic_project::{ProjectModule, VisualBasicProject};
use ferroui_visualbasic_runtime::{Environment, Fault, FileInfo, FileSystem, Outcome, Value};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

mod cases;
mod members;
mod motion;

/// A red picture of 40 x 20 pixels.
pub(crate) const PICTURE: &[u8] =
    b"\x89PNG\x0d\x0a\x1a\x0a\x00\x00\x00\x0dIHDR\x00\x00\x00(\x00\x00\x00\x14\x08\x02\x00\x00\x00p$\xe8\
    \xec\x00\x00\x00$IDATx\xdac8!'7 \x88a\xd4\xe2Q\x8bG-\x1e\xb5x\xd4\xe2Q\x8bG-\x1e\xb5x\xe4X\x0c\x00R\
    \xe1,\xaeN\xe1\x05\xb0\x00\x00\x00\x00IEND\xaeB`\x82";

/// A sound of 800 samples with 8 bits, 8000 in a second.
pub(crate) fn sound() -> Vec<u8> {
    let mut data =
        b"RIFF\x44\x03\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x40\x1f\0\0\x01\0\x08\0data\x20\x03\0\0".to_vec();
    data.resize(data.len() + 800, 128);
    data
}

/// Files in the memory: `C:\picture.png` and `C:\sound.wav`, and what macros write.
#[derive(Clone)]
pub(crate) struct Files(Rc<RefCell<BTreeMap<String, Vec<u8>>>>);

impl Files {
    fn new() -> Self {
        let files = [("C:\\picture.png", PICTURE.to_vec()), ("C:\\sound.wav", sound())];
        Self(Rc::new(RefCell::new(files.into_iter().map(|(path, data)| (path.to_lowercase(), data)).collect())))
    }

    pub fn put(&self, path: &str, data: Vec<u8>) {
        self.0.borrow_mut().insert(path.to_lowercase(), data);
    }

    pub fn get(&self, path: &str) -> Option<Vec<u8>> {
        self.0.borrow().get(&path.to_lowercase()).cloned()
    }
}

impl FileSystem for Files {
    fn read(&self, path: &str) -> Outcome<Vec<u8>> {
        self.get(path).ok_or_else(|| Fault::error(53))
    }

    fn write(&self, path: &str, content: &[u8]) -> Outcome<()> {
        self.put(path, content.to_vec());
        Ok(())
    }

    fn info(&self, _path: &str) -> Outcome<FileInfo> {
        Err(Fault::error(53))
    }

    fn list(&self, _folder: &str) -> Outcome<Vec<FileInfo>> {
        Ok(Vec::new())
    }

    fn delete(&self, path: &str) -> Outcome<()> {
        self.0.borrow_mut().remove(&path.to_lowercase()).map(drop).ok_or_else(|| Fault::error(53))
    }

    fn rename(&self, _from: &str, _to: &str) -> Outcome<()> {
        Err(Fault::error(70))
    }

    fn create_folder(&self, _path: &str) -> Outcome<()> {
        Err(Fault::error(70))
    }

    fn delete_folder(&self, _path: &str) -> Outcome<()> {
        Err(Fault::error(70))
    }

    fn current_folder(&self) -> String {
        "C:\\".into()
    }

    fn change_folder(&self, _path: &str) -> Outcome<()> {
        Ok(())
    }

    fn separator(&self) -> char {
        '\\'
    }
}

impl Environment for Files {
    fn files(&self) -> Option<Rc<dyn FileSystem>> {
        Some(Rc::new(self.clone()))
    }

    fn now(&self) -> f64 {
        46_000.5
    }
}

/// An application with a presentation that has one slide with a title.
pub(crate) struct Stage {
    pub files: Files,
    pub app: PowerPoint,
    pub deck: Rc<MemoryDeck>,
    code: String,
}

fn renderer() -> Rc<SlideRenderer> {
    let backend = Renderer::new().unwrap();
    let locator = FerroLocator::current_mutable();
    locator.bind::<dyn IFontManagerImpl>().to_constant(backend.font_manager().clone());
    locator.bind::<dyn ITextShaperImpl>().to_constant(backend.text_shaper().unwrap().clone());
    locator.bind::<dyn IPlatformRenderInterface>().to_constant(backend.render_interface().clone());
    let text = ferroui_document_text::TextContext::new();
    Rc::new(SlideRenderer::new(backend.render_interface().clone(), text))
}

/// A presentation with these macros, and with a class module that is called `Events`.
pub(crate) fn stage_with(code: &str, of_class: &str) -> Stage {
    let host = Rc::new(MemoryHost::new(renderer()));
    let files = Files::new();
    host.set_environment(Rc::new(files.clone()));
    let app = PowerPoint::new(host.clone());
    let deck = host.add_deck(&app, "Presentation1", Presentation::new());
    let mut project = VisualBasicProject::new("VBAProject");
    project.modules.push(ProjectModule::standard("Module1", code));
    if !of_class.is_empty() {
        project.modules.push(ProjectModule::class("Events", of_class));
    }
    deck.macros().set_project(Some(project));
    deck.macros().set_enabled(true);
    let problems = deck.macros().compilation().problems.clone();
    assert!(problems.iter().all(|problem| problem.is_warning), "{problems:#?}");
    Stage { files, app, deck, code: code.to_owned() }
}

pub(crate) fn stage(code: &str) -> Stage {
    stage_with(code, "")
}

impl Stage {
    pub fn run(&self, name: &str) -> Value {
        match self.deck.run(&self.app, name) {
            Ok(value) => value,
            Err(error) => panic!("{name}: error {} {} in `{}`", error.number, error.description, self.failed_line()),
        }
    }

    fn failed_line(&self) -> String {
        let Some(at) = self.deck.failure().and_then(|frame| frame.statement) else { return String::new() };
        let rest = &self.code[at.start as usize..];
        rest.lines().next().unwrap_or_default().to_owned()
    }

    pub fn error(&self, name: &str) -> (i32, String) {
        let error = self.deck.run(&self.app, name).expect_err("the macro fails");
        (error.number, error.description.to_str())
    }
}

/// Runs statements, and gives what the last of them leaves in the function `Main`. `S` is the first
/// slide, and `T` a rectangle on it.
pub(crate) fn result(statements: &str) -> Value {
    let stage = stage(&format!(
        "Option Explicit\nFunction Main()\nDim S As Slide, T As Shape\nSet S = ActivePresentation.Slides(1)\n\
         Set T = S.Shapes.AddShape(msoShapeRectangle, 100, 50, 200, 80)\n{statements}\nEnd Function\n"
    ));
    stage.run("Main")
}

/// The same as a text.
pub(crate) fn text(statements: &str) -> String {
    result(statements).to_str().unwrap()
}

#[test]
fn slides_are_added_moved_and_deleted() {
    let stage = stage(
        "Function Main()
            Dim S As Slide
            With ActivePresentation.Slides
                Set S = .Add(2, ppLayoutText)
                S.Shapes(1).TextFrame.TextRange.Text = \"Two\"
                S.Shapes(2).TextFrame.TextRange.Text = \"A\" & vbCr & \"B\"
                Set S = .AddSlide(3, ActivePresentation.SlideMaster.CustomLayouts(7))
                S.Name = \"Blank\"
                .Item(2).Duplicate
                .Item(4).MoveTo 1
                Main = .Count & \" \" & .Item(1).Name & \" \" & S.SlideIndex & \" \" & .Item(1).Layout
                .FindBySlideID(S.SlideID).Delete
                Main = Main & \" \" & .Count
            End With
        End Function",
    );
    assert_eq!(stage.run("Main").to_str().unwrap(), "4 Blank 1 12 3");
    let document = stage.deck.document();
    assert_eq!(document.slide(1).title().as_deref(), Some("Two"));
    assert_eq!(document.slide(2).title().as_deref(), Some("Two"));
    // All of it is one step.
    let mut editor = stage.deck.editor();
    assert_eq!(editor.undo_name(), Some("Macro"));
    assert!(editor.undo());
    assert_eq!(editor.document().slide_count(), 1);
    assert!(!editor.undo());
}

#[test]
fn shapes_are_added_and_placed() {
    assert_eq!(
        text("Main = T.Left & \" \" & T.Top & \" \" & T.Width & \" \" & T.Height & \" \" & T.Name"),
        "100 50 200 80 Rectangle 3"
    );
    assert_eq!(
        text("T.Left = 10: T.IncrementTop 5: T.Rotation = 30: Main = T.Left & \" \" & T.Top & \" \" & T.Rotation"),
        "10 55 30"
    );
    assert_eq!(text("T.LockAspectRatio = msoTrue: T.Width = 100: Main = T.Height"), "40");
    assert_eq!(text("T.ScaleHeight 2, msoFalse: Main = T.Height"), "160");
    assert_eq!(text("T.Name = \"Box\": Main = S.Shapes(\"box\").Id = T.Id"), "True");
    assert_eq!(text("T.Visible = msoFalse: Main = S.Shapes(3).Visible & T.HasTextFrame"), "0-1");
    assert_eq!(text("T.ZOrder msoSendToBack: Main = T.ZOrderPosition & S.Shapes(1).Name"), "1Rectangle 3");
    assert_eq!(text("T.Flip msoFlipHorizontal: Main = T.HorizontalFlip & T.VerticalFlip"), "-10");
    assert_eq!(text("T.Delete: Main = S.Shapes.Count"), "2");
    assert_eq!(text("Dim D: Set D = T.Duplicate: Main = TypeName(D) & D.Count & S.Shapes.Count"), "ShapeRange14");
    assert_eq!(text("T.AutoShapeType = msoShapeOval: Main = T.AutoShapeType & T.Type"), "91");
}

#[test]
fn several_shapes_are_one_range() {
    let of = |rest: &str| {
        text(&format!(
            "Dim U As Shape, R As ShapeRange: Set U = S.Shapes.AddShape(msoShapeOval, 400, 200, 50, 50)
             U.Name = \"U\": T.Name = \"T\": Set R = S.Shapes.Range(Array(\"T\", \"U\"))\n{rest}"
        ))
    };
    assert_eq!(
        of("R.Fill.ForeColor.RGB = vbRed: Main = U.Fill.ForeColor.RGB & \" \" & T.Fill.ForeColor.RGB"),
        "255 255"
    );
    assert_eq!(of("R.Align msoAlignTops, msoFalse: Main = U.Top"), "50");
    assert_eq!(
        of("Dim G: Set G = R.Group: Main = G.GroupItems.Count & G.Type & G.Left & \" \" & G.Width & \" \" & G.Height"),
        "26100 350 200"
    );
    assert_eq!(of("Dim G: Set G = R.Group: G.Ungroup.Item(2).Delete: Main = S.Shapes.Count"), "3");
    assert_eq!(of("Main = R.Count & R(1).Name & R.Left"), "2T100");
    assert_eq!(
        of("Dim X, N: For Each X In S.Shapes: N = N & X.Name & \",\": Next: Main = N"),
        "Title 1,Subtitle 2,T,U,"
    );
}

#[test]
fn texts_are_written_and_searched() {
    let of = |rest: &str| {
        text(&format!(
            "Dim R As TextRange: Set R = T.TextFrame.TextRange\n\
             R.Text = \"The quick fox. It runs.\" & vbCr & \"Second line\"\n{rest}"
        ))
    };
    assert_eq!(
        of("Main = R.Paragraphs.Count & R.Paragraphs(2).Text & R.Length & T.HasTextFrame & T.TextFrame.HasText"),
        "2Second line35-1-1"
    );
    assert_eq!(
        of("Main = R.Words(2).Text & \"|\" & R.Sentences(2).Text & \"|\" & R.Characters(5, 5).Text"),
        "quick |It runs.\r|quick"
    );
    assert_eq!(of("R.Characters(1, 3).Font.Bold = msoTrue: Main = R.Font.Bold & R.Characters(1, 3).Font.Bold & R.Runs(1).Text"), "-2-1The");
    assert_eq!(of("Main = R.Find(\"Runs\").Start & (R.Find(\"nothing\") Is Nothing)"), "19True");
    assert_eq!(of("Dim F: Set F = R.Replace(\"fox\", \"dog\"): Main = R.Words(3).Text & F.Text"), "dogdog");
    assert_eq!(
        of("R.InsertAfter(\"!\").Font.Size = 30: Main = R.Text & R.Characters(R.Length, 1).Font.Size"),
        "The quick fox. It runs.\rSecond line!30"
    );
    assert_eq!(of("R.Paragraphs(2).Delete: R.ChangeCase ppCaseUpper: Main = R.Text"), "THE QUICK FOX. IT RUNS.\r");
    assert_eq!(of("With R.Paragraphs(1).ParagraphFormat: .Alignment = ppAlignRight: .SpaceAfter = 6: End With
        Main = R.ParagraphFormat.Alignment & R.Paragraphs(1).ParagraphFormat.Alignment & R.Paragraphs(2).ParagraphFormat.Alignment"), "-232");
    assert_eq!(of("With R.ParagraphFormat.Bullet: .Visible = msoTrue: .Type = ppBulletNumbered: .Style = ppBulletArabicPeriod: End With
        Main = R.Paragraphs(2).ParagraphFormat.Bullet.Number & R.Paragraphs(2).ParagraphFormat.Bullet.Type"), "22");
    assert_eq!(
        of("R.Font.Name = \"Georgia\": R.Font.Color.RGB = RGB(1, 2, 3): Main = R.Font.Name & Hex(R.Font.Color.RGB)"),
        "Georgia30201"
    );
    assert_eq!(of("R.Paragraphs(2).IndentLevel = 2: Main = R.Paragraphs(2).IndentLevel & R.IndentLevel"), "2-2");
    assert_eq!(of("T.TextFrame.WordWrap = msoFalse: T.TextFrame.MarginLeft = 20: Main = T.TextFrame.WordWrap & T.TextFrame.MarginLeft & T.TextFrame.Orientation"), "0201");
}

#[test]
fn errors_say_what_was_wrong() {
    let fails = |code: &str| stage(&format!("Sub Main()\n{code}\nEnd Sub")).error("Main");
    let (number, text) = fails("ActivePresentation.Slides(5).Delete");
    assert_eq!(number, -2_147_188_160, "{text}");
    assert!(text.contains("Integer out of range. 5 is not in the valid range of 1 to 1."), "{text}");
    let (_, text) = fails("ActivePresentation.Slides(1).Shapes(\"Nobody\").Delete");
    assert!(text.contains("Item Nobody not found in the Shapes collection."), "{text}");
    let (_, text) = fails("Dim S: Set S = ActivePresentation.Slides(1).Shapes(1): S.Delete: S.Left = 1");
    assert!(text.contains("Object does not exist"), "{text}");
    assert_eq!(fails("Dim X: Set X = Nothing: X.Left = 1").0, 91);
}

#[test]
fn questions_wait_for_an_answer() {
    let stage = stage(
        "Function Main()
            If MsgBox(\"Go on?\", vbYesNo) = vbYes Then Main = InputBox(\"Name\") Else Main = \"no\"
        End Function",
    );
    stage.deck.set_answers(vec![Value::Long(6), Value::text("Ann")]);
    assert_eq!(stage.run("Main").to_str().unwrap(), "Ann");
    assert_eq!(stage.deck.take_questions(), ["Go on?", "Name"]);
}

/// Reads the macros of every presentation in a folder, writes them again, and says what the compiler
/// has against them: `PRESENTATIONS=FOLDER cargo test -p ferroui-presentation-automation --lib --
/// --ignored --nocapture macros_of_a_folder`.
#[test]
#[ignore = "it needs a folder with files"]
fn macros_of_a_folder_are_read() {
    let folder = std::env::var("PRESENTATIONS").expect("a folder");
    let mut paths: Vec<_> = std::fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path()).collect();
    paths.sort();
    let app = PowerPoint::new(Rc::new(MemoryHost::new(renderer())));
    for (path, id) in paths.iter().zip(1..) {
        let Some(data) = std::fs::read(path).ok().and_then(|data| Presentation::open(data).ok()) else { continue };
        let Some(data) = data.macros() else { continue };
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let project = match VisualBasicProject::from_binary(&data) {
            Ok(project) => project,
            Err(error) => {
                println!("{name}: {error}");
                continue;
            }
        };
        let again = VisualBasicProject::from_binary(&project.to_binary().unwrap()).unwrap();
        let codes = |project: &VisualBasicProject| -> Vec<(String, String)> {
            project.modules.iter().map(|module| (module.name.clone(), module.code.clone())).collect()
        };
        assert_eq!(codes(&again), codes(&project), "{name}");
        let lines: usize = project.modules.iter().map(|module| module.code.lines().count()).sum();
        let macros = app.macros_of(id);
        macros.set_project(Some(project));
        let compilation = macros.compilation();
        let problem = compilation.first_error().map(|problem| problem.message.clone());
        println!(
            "{name}: {} modules, {lines} lines, {}",
            codes(&again).len(),
            problem.as_deref().unwrap_or("compiled")
        );
    }
}
