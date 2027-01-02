//! Saves pictures of the window without a screen.
//!
//! `cargo run -p presentation-studio --no-default-features --features preview --bin presentation-studio-preview -- FOLDER [PRESENTATION]`

use ferroui_base::input::{Key, PhysicalKey, RawInputModifiers};
use ferroui_base::media::imaging::{BitmapEncoderOptions, PngBitmapEncoderOptions};
use ferroui_base::styling::ThemeVariant;
use ferroui_base::threading::{CancellationToken, Dispatcher, DispatcherFrame, DispatcherPriority, DispatcherTimer};
use ferroui_base::{Point, Size};
use ferroui_controls::{AppBuilder, Application, ListBox, SizeToContent, TopLevel, Window};
use ferroui_controls_office::known_equations;
use ferroui_controls_presentation::{EditorCommand, EditorFlyout, EditorPane};
use ferroui_drawingml::color::DrawingColor;
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::geometry::{Merge, PresetShape};
use ferroui_drawingml::properties::Geometry;
use ferroui_drawingml::table::BuiltInStyle;
use ferroui_drawingml::text::TextBody;
use ferroui_drawingml::transform::EmuRect;
use ferroui_openxml_charts::{ChartKind, Part, Stacking};
use ferroui_openxml_diagram::LayoutKind;
use ferroui_platform_integration::headless::{
    FerroHeadlessPlatform, FerroHeadlessPlatformExtensions, FerroHeadlessPlatformOptions, HeadlessUnitTestSession,
    HeadlessWindowExtensions,
};
use ferroui_platform_integration::{HarfBuzzApplicationExtensions, VelloApplicationExtensions};
use ferroui_presentation::edit::{Editor, EffectTrigger, MediaFile, Selection};
use ferroui_presentation::model::{PlaceholderKind, Presentation, Shape};
use ferroui_presentation::timing::Preset;
use presentation_studio::{theme, Studio};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

/// Lets the application run for a while.
fn run(milliseconds: u64) {
    FerroHeadlessPlatform::force_render_timer_tick(1);
    let frame = DispatcherFrame::new();
    let end = frame.clone();
    let _timer = DispatcherTimer::run_once(
        move || end.set_continue(false),
        Duration::from_millis(milliseconds),
        DispatcherPriority::NORMAL,
    );
    Dispatcher::ui_thread().push_frame(&frame);
}

fn press(window: &Window, key: Key) {
    window.key_press(key, RawInputModifiers::NONE, PhysicalKey::None, None);
    window.key_release(key, RawInputModifiers::NONE, PhysicalKey::None, None);
}

fn save(window: &Window, path: &Path) {
    run(120);
    let picture = window.capture_rendered_frame().expect("a picture of the window");
    let mut file = std::fs::File::create(path).expect("the picture can be created");
    let options = BitmapEncoderOptions::Png(PngBitmapEncoderOptions::default());
    picture.save(&mut file, &options).expect("the picture can be written");
}

/// A picture of each of the menus that there are for what is selected.
fn save_flyouts(studio: &Studio, folder: &Path, flyouts: &[EditorFlyout]) {
    for flyout in flyouts {
        let Some(content) = studio.editor().flyout_content(*flyout, Rc::new(|| {})) else { continue };
        let menu = Window::new();
        menu.set_size_to_content(SizeToContent::WIDTH_AND_HEIGHT);
        menu.set_content(Some(Rc::new(content)));
        menu.show();
        run(200);
        save(&menu, &folder.join(format!("flyout-{}.png", flyout.name())));
        menu.close();
    }
}

/// The bar above a file with macros, their list, and what they ask and say.
fn save_macros(studio: &Studio, folder: &Path) {
    let own = || studio.macros().macros_of(studio.editor()).expect("the presentation is open");
    own().change_project(|project| {
        project.modules.clear();
        project.add_macro_text(
            "Sub Agenda()\nMsgBox \"Add a slide with the agenda?\", vbYesNo + vbQuestion, \"Agenda\"\nEnd Sub",
        );
        project.add_macro_text("Sub Tidy()\nActivePresentation.Slides(99).Delete\nEnd Sub");
    });
    let document = studio.session().document();
    studio.session().open(document, Some(Path::new("Results.pptm")));
    let (window, ribbon) = (studio.window(), studio.ribbon().ribbon());
    ribbon.select_tab_id("developer");
    run(200);
    save(window, &folder.join("macros-bar.png"));
    studio.editor().execute(EditorCommand::EnableMacros);
    studio.editor().execute(EditorCommand::ShowMacros);
    run(200);
    save(window, &folder.join("macros-list.png"));
    press(window, Key::Escape);
    studio.editor().execute(EditorCommand::MacroSecurity);
    run(200);
    save(window, &folder.join("macros-security.png"));
    press(window, Key::Escape);
    for (name, key) in [("Agenda", Key::Enter), ("Tidy", Key::Escape)] {
        studio.macros().run(name);
        run(200);
        save(window, &folder.join(format!("macros-{}.png", name.to_lowercase())));
        press(window, key);
        run(50);
    }
    // The editor for Visual Basic, where the error is.
    let editor = studio.macros().visual_basic();
    editor.show_macro(&own(), "Tidy");
    run(200);
    let window = TopLevel::get_top_level(Some(&editor.control())).and_then(|top| top.cast::<Window>());
    save(&window.expect("the editor has a window"), &folder.join("visual-basic.png"));
    editor.hide();
}

fn main() {
    let mut arguments = std::env::args_os().skip(1);
    let folder = PathBuf::from(arguments.next().expect("a folder for the pictures"));
    std::fs::create_dir_all(&folder).expect("the folder can be created");
    let path = arguments.next().map(PathBuf::from);
    let session = HeadlessUnitTestSession::start_new(|| {
        AppBuilder::configure::<Application>()
            .with(Rc::new(theme::font_options()))
            .use_vello()
            .use_harfbuzz()
            .use_headless(FerroHeadlessPlatformOptions { use_headless_drawing: false, ..Default::default() })
            .after_setup(|_| {
                let application = Application::current().expect("an application");
                application.set_requested_theme_variant(Some(ThemeVariant::light()));
                theme::install(&application);
            })
    });
    let done = session.dispatch(
        move || {
            let studio = Studio::new();
            if let Some(path) = &path {
                assert!(studio.editor().open_path(path), "the presentation can be read");
            }
            let window = studio.window().clone();
            window.show();
            run(400);
            let ribbon = studio.ribbon().ribbon().clone();
            for tab in ["home", "insert", "draw", "design", "transitions", "animations", "show", "review", "view"] {
                ribbon.select_tab_id(tab);
                save(&window, &folder.join(format!("{tab}.png")));
            }
            let first = studio.session().edit(|editor| {
                let first = editor.sheet().shapes.iter().map(|shape| shape.id).next();
                if let Some(first) = first {
                    editor.select(Selection::shape(first));
                }
                first
            });
            if first.is_some() {
                run(50);
                ribbon.select_tab_id("shape");
                save(&window, &folder.join("shape.png"));
                studio.editor().execute(EditorCommand::Numbering);
                for (command, name) in [
                    (EditorCommand::FontOptions, "font"),
                    (EditorCommand::BulletOptions, "bullets"),
                    (EditorCommand::ParagraphOptions, "paragraph"),
                    (EditorCommand::SizeOptions, "size"),
                ] {
                    studio.editor().execute(command);
                    run(600);
                    save(&window, &folder.join(format!("format-{name}.png")));
                }
                studio.editor().show_pane(None);
                studio.editor().execute(EditorCommand::Undo);
            }
            studio.session().edit(|editor| {
                editor.select(Selection::default());
                editor.insert_equation(Some(known_equations().items[5].math()));
            });
            run(200);
            assert!(ribbon.select_tab_id("equation"), "the equation has a tab");
            save(&window, &folder.join("equation.png"));
            studio.session().edit(|editor| {
                editor.new_slide(None);
                editor.insert_chart(ChartKind::Column(Stacking::None));
            });
            run(600);
            for tab in ["chartDesign", "chartFormat"] {
                assert!(ribbon.select_tab_id(tab), "the chart has tabs");
                save(&window, &folder.join(format!("{tab}.png")));
            }
            studio.editor().execute(EditorCommand::EditChartData);
            ribbon.select_tab_id("chartDesign");
            save(&window, &folder.join("chart-data.png"));
            studio.editor().execute(EditorCommand::EditChartData);
            studio.session().edit(|editor| editor.select_chart_part(Some(Part::Legend)));
            studio.editor().execute(EditorCommand::FormatPane);
            save(&window, &folder.join("chart-part.png"));
            let line = ChartKind::Line { stacking: Stacking::None, has_markers: true };
            let axis = studio.session().edit(|editor| {
                editor.set_chart_series_kind(2, line, false);
                editor.chart_parts().into_iter().rfind(|part| matches!(part, Part::Axis(_)))
            });
            studio.editor().show_pane(Some(EditorPane::Format));
            for (name, part) in [("chart-axis", axis), ("chart-series", Some(Part::Series { group: 1, series: 0 }))] {
                studio.session().edit(|editor| editor.select_chart_part(part));
                run(400);
                save(&window, &folder.join(format!("{name}.png")));
            }
            studio.editor().show_pane(None);
            use EditorFlyout as F;
            save_flyouts(&studio, &folder, &[F::InsertChart, F::ChartKinds, F::ChartLayouts, F::ChartColors, F::ChartStyles]);
            studio.editor().show_pane(None);
            studio.session().edit(|editor| {
                editor.new_slide(None);
                let texts = [(0, "Chair"), (1, "Design"), (2, "Ada"), (2, "Ben"), (1, "Sales"), (2, "Cleo")];
                editor.insert_diagram(LayoutKind::OrganizationChart, &texts);
                let node = editor.diagram_outline().expect("the diagram is selected")[1].id.clone();
                editor.select_diagram_node(&node);
            });
            studio.editor().execute(EditorCommand::DiagramTextPane);
            run(1_500);
            assert!(ribbon.select_tab_id("diagramDesign"), "the diagram has a tab");
            save(&window, &folder.join("smartart.png"));
            save_flyouts(&studio, &folder, &[F::InsertDiagram, F::DiagramStyles, F::DiagramColors]);
            #[cfg(target_os = "linux")]
            {
                ferroui_spelling::DictionaryChecker::register();
                studio.session().edit(|editor| {
                    editor.new_slide(None);
                    let text = TextBody::new("A recieved leter about the the colour of teh new bulding in Warsaw.");
                    let at = EmuRect::new(1_500_000, 2_000_000, 7_000_000, 1_200_000);
                    editor.insert_shape("Insert Text Box", Shape::text_box(text, at), "TextBox");
                    editor.set_language("en-US");
                });
                studio.editor().execute(EditorCommand::Spelling);
                assert!(ribbon.select_tab_id("review"));
                run(1_500);
                save(&window, &folder.join("spelling.png"));
            }
            studio.editor().show_pane(None);
            if let Some(path) = &path {
                let source = std::fs::read(path).ok().and_then(|data| Presentation::open(data).ok());
                studio.editor().reuse_slides("Other.pptx", source.expect("the presentation that is open"));
                save(&window, &folder.join("reuse.png"));
            }
            studio.session().edit(|editor| {
                editor.new_slide(None);
                let (arrow, heart) = (PresetShape::from_name("rightArrow"), PresetShape::from_name("heart"));
                for (index, shape) in arrow.into_iter().chain(heart).enumerate() {
                    let at = EmuRect::new(1_500_000 + index as i64 * 2_500_000, 2_000_000, 3_500_000, 2_500_000);
                    editor.insert_shape("Insert Shape", Shape::drawn(Geometry::preset(shape), at), "Shape");
                }
            });
            studio.editor().show_pane(None);
            run(600);
            ribbon.select_tab_id("shape");
            studio.editor().execute(EditorCommand::EditPoints);
            save(&window, &folder.join("points.png"));
            studio.editor().execute(EditorCommand::EditPoints);
            studio.session().edit(|editor| {
                let drawn = editor.sheet().shapes.iter().rev().take(2).map(|shape| shape.id).collect();
                editor.select(Selection::shapes(drawn));
            });
            save_flyouts(&studio, &folder, F::ALL);
            studio.session().edit(|editor| {
                editor.merge_shapes(Merge::Combine);
                let image: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="120"><defs>
                    <linearGradient id="a"><stop offset="0" stop-color="#2b7cd3"/><stop offset="1" stop-color="#84db55"/>
                    </linearGradient></defs><rect width="200" height="120" rx="24" fill="url(#a)"/>
                    <g opacity="0.5"><circle cx="80" cy="60" r="40" fill="#fff"/><circle cx="120" cy="60" r="40"
                    fill="#fff"/></g></svg>"##;
                editor.insert_picture(&image.to_vec().into(), "Two circles", Some(Point::new(700.0, 420.0)));
            });
            run(1_500);
            assert!(ribbon.select_tab_id("picture"), "the picture has a tab");
            save(&window, &folder.join("merged.png"));
            studio.editor().execute(EditorCommand::CompressPictures);
            save(&window, &folder.join("compress.png"));
            studio.editor().close_dialog();
            studio.session().edit(|editor| {
                editor.new_slide(None);
                editor.insert_table(4, 5, None, BuiltInStyle::DEFAULT);
            });
            run(1_500);
            for tab in ["tableDesign", "tableLayout"] {
                assert!(ribbon.select_tab_id(tab), "the table has tabs");
                save(&window, &folder.join(format!("{tab}.png")));
            }
            save_flyouts(&studio, &folder, &[F::Languages]);
            let session = studio.editor().session().expect("a presentation is open");
            session.edit(|editor| {
                let poster: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="480" height="270"><rect
                    width="480" height="270" fill="#1f3a5f"/><path d="M0,270 L150,110 L240,200 L330,90 L480,270 Z"
                    fill="#7fb069"/><circle cx="390" cy="60" r="28" fill="#ffd166"/></svg>"##;
                let video = MediaFile {
                    data: (&b"only its first frame is seen"[..]).into(),
                    extension: "mp4".into(),
                    content_type: "video/mp4".into(),
                    is_video: true,
                    size: Size::new(480.0, 270.0),
                    poster: poster.into(),
                };
                editor.insert_media(&video, "Video", None);
                editor.change_media_playback("Fade", |playback| playback.cut.fade_in = 500.0);
                editor.add_bookmark("Start of the song", 2_500.0);
            });
            studio.editor().execute(EditorCommand::TrimMedia);
            run(1_500);
            assert!(ribbon.select_tab_id("playback"), "the video has a tab");
            save(&window, &folder.join("playback.png"));
            save_flyouts(&studio, &folder, &[F::AddAnimation]);
            session.edit(|editor| {
                let video = editor.selection().single().expect("the video is selected");
                let star = PresetShape::from_name("star5").expect("a star");
                let at = EmuRect::new(600_000, 600_000, 1_800_000, 1_800_000);
                editor.insert_shape("Insert Shape", Shape::drawn(Geometry::preset(star), at), "Star");
                editor.animate(Preset::all().iter().find(|preset| preset.name == "Fly In"), None, false);
                let bookmark = Some("Start of the song".to_owned());
                editor.set_effect_trigger(Some(EffectTrigger { shape: video, bookmark }));
            });
            studio.editor().show_pane(Some(EditorPane::Animation));
            run(1_500);
            ribbon.select_tab_id("animations");
            save(&window, &folder.join("animation-pane.png"));
            studio.editor().show_pane(None);
            // The cells of a workbook in the slide.
            session.edit(|editor| editor.new_slide(None));
            studio.editor().execute(EditorCommand::InsertSpreadsheet);
            run(600);
            for row in [["Product", "2025", "2026"], ["Chairs", "120", "155"], ["Tables", "48", "61"]] {
                for text in row {
                    window.key_text_input(text);
                    press(&window, Key::Tab);
                }
                press(&window, Key::Enter);
            }
            run(1_500);
            save(&window, &folder.join("object-cells.png"));
            studio.editor().execute(EditorCommand::EditObject);
            studio.editor().execute(EditorCommand::InsertSummaryZoom);
            run(200);
            save(&window, &folder.join("zoom-dialog.png"));
            studio.editor().close_dialog();
            session.edit(|editor| {
                let count = editor.document().slide_count();
                editor.insert_summary(&(0..count).step_by(3).collect::<Vec<_>>());
            });
            // The pictures of all slides are drawn anew before the ribbon has its turn.
            run(5_000);
            assert!(ribbon.select_tab_id("zoomFormat"), "the summary has a tab");
            save(&window, &folder.join("zoom.png"));
            studio.editor().execute(EditorCommand::MasterView);
            run(1_500);
            assert!(ribbon.select_tab_id("master"), "the masters have a tab");
            save(&window, &folder.join("master.png"));
            let session = studio.editor().session().expect("a presentation is open");
            studio.editor().execute(EditorCommand::InsertLayout);
            session.edit(|editor| {
                let place = |left: i64| EmuRect::new(left * 914_400, 1_828_800, 4_572_000, 3_657_600);
                editor.insert_placeholder(PlaceholderKind::Object, false, place(1));
                editor.insert_placeholder(PlaceholderKind::Picture, false, place(7));
            });
            run(1_500);
            ribbon.select_tab_id("master");
            save(&window, &folder.join("layout.png"));
            studio.editor().execute(EditorCommand::DeleteLayout);
            studio.editor().execute(EditorCommand::HandoutMasterView);
            studio.editor().execute(EditorCommand::HeaderFooter);
            run(600);
            save(&window, &folder.join("handout-footers.png"));
            studio.editor().close_dialog();
            assert!(ribbon.select_tab_id("paper"), "the pages have a tab");
            save(&window, &folder.join("handout-master.png"));
            studio.editor().execute(EditorCommand::CloseMaster);
            studio.editor().execute(EditorCommand::CheckAccessibility);
            ribbon.select_tab_id("review");
            run(600);
            save(&window, &folder.join("accessibility.png"));
            // Another version of the presentation, with a few changes.
            let mut other = Editor::new(session.renderer(), session.read(|editor| editor.document().clone()));
            other.select_slides(&[1], 1);
            let shapes: Vec<u32> = other.sheet().shapes.iter().map(|shape| shape.id).collect();
            other.select(Selection::shape(shapes[0]));
            other.move_shapes(400_000, 300_000);
            other.set_fill(&Fill::Solid(DrawingColor::rgb(0xFF_D9_3D)));
            other.select(Selection::shape(shapes[shapes.len() - 1]));
            other.delete();
            other.new_slide(None);
            other.toggle_slides_hidden();
            studio.editor().compare_with("Review copy.pptx", other.document().clone());
            run(1_000);
            let visuals: Vec<_> = window.get_visual_descendants().collect();
            let mut lists = visuals.iter().filter_map(|visual| visual.downcast_ref::<ListBox>());
            if let Some(list) = lists.find(|list| list.item_count() == 3) {
                list.set_selected_index(0);
            }
            run(1_000);
            save(&window, &folder.join("compare.png"));
            studio.editor().show_pane(None);
            let drop = |color: &str| {
                format!(
                    r##"<svg xmlns="http://www.w3.org/2000/svg" width="400" height="300"><rect width="400" height="300"
                    fill="{color}"/><circle cx="200" cy="150" r="90" fill="#ffffff"/></svg>"##
                )
            };
            let pictures = [("Beach", "#4d96ff"), ("Forest", "#6bcb77"), ("Sunset", "#ff6b6b")];
            let pictures = pictures.map(|(name, color)| (drop(color).into_bytes().into(), name.to_owned()));
            studio.editor().ask_for_album(pictures.to_vec());
            run(200);
            save(&window, &folder.join("album-dialog.png"));
            studio.editor().close_dialog();
            studio.editor().execute(EditorCommand::GrayscaleView);
            run(200);
            save(&window, &folder.join("grayscale.png"));
            studio.editor().execute(EditorCommand::ColorView);
            studio.editor().execute(EditorCommand::ExportVideo);
            run(200);
            save(&window, &folder.join("video-dialog.png"));
            studio.editor().close_dialog();
            studio.editor().execute(EditorCommand::InspectDocument);
            run(200);
            save(&window, &folder.join("inspect.png"));
            studio.editor().close_dialog();
            studio.editor().execute(EditorCommand::EncryptWithPassword);
            run(200);
            save(&window, &folder.join("encrypt.png"));
            studio.editor().close_dialog();
            studio.editor().execute(EditorCommand::MarkAsFinal);
            run(1_500);
            save(&window, &folder.join("final.png"));
            studio.editor().execute(EditorCommand::EditAnyway);
            ribbon.set_is_backstage_open(true);
            run(200);
            for page in ["New", "Open", "Info", "Print", "Export"] {
                studio.backstage().select(page);
                run(250);
                save(&window, &folder.join(format!("file-{}.png", page.to_lowercase())));
            }
            ribbon.set_is_backstage_open(false);
            save_macros(&studio, &folder);
            window.close();
        },
        CancellationToken::none(),
    );
    done.wait().expect("the pictures are made");
}
