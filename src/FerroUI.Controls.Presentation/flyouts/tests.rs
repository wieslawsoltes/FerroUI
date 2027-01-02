//! Tests of the flyouts: what they have for what is selected, and what a choice does.

use super::EditorFlyout as F;
use crate::commands::EditorCommand;
use crate::editor::PresentationEditor;
use crate::tests::{run, session, settle, video, window_with, Stage, NONE, PICTURE};
use ferroui_base::interactivity::RoutedEventArgs;
use ferroui_base::{ObjectType, Point, Ref, StaticType, Visual};
use ferroui_controls::{Button, Control, MenuFlyout, TextBlock};
use ferroui_controls_office::{icon_names, ColorPalette, PaletteColor, ShapeGallery, TableSizePicker, TileGallery};
use ferroui_drawingml::color::{SchemeColor, SchemeSlot};
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::geometry::PresetShape;
use ferroui_drawingml::picture::PictureEffect;
use ferroui_drawingml::properties::Geometry;
use ferroui_drawingml::text::{Bullet, TextBody};
use ferroui_drawingml::transform::EmuRect;
use ferroui_openxml::units::pixels_to_emu;
use ferroui_openxml_charts::ChartKind;
use ferroui_openxml_diagram::LayoutKind;
use ferroui_presentation::edit::{Selection, TextPlace};
use ferroui_presentation::model::{Shape, SheetRef};
use ferroui_presentation::transition::TransitionKind;
use std::cell::Cell;
use std::rc::Rc;

/// The same work in the order of a tree: the first control of a kind.
fn first<T: ObjectType + StaticType>(root: &Ref<Visual>) -> Option<Ref<T>> {
    root.visual_children().to_vec().iter().find_map(|child| child.clone().cast::<T>().or_else(|| first(child)))
}

struct Opened {
    content: Ref<Control>,
    window: Ref<ferroui_controls::Window>,
    is_done: Rc<Cell<bool>>,
}

impl Opened {
    fn part<T: ObjectType + StaticType>(&self) -> Ref<T> {
        first(&self.window.clone().upcast::<Visual>()).expect("the flyout has such a control")
    }

    /// Takes the tile, after it was seen on the slide.
    fn pick(&self, index: usize) {
        let gallery = self.part::<TileGallery>();
        gallery.preview(Some(index));
        settle();
        gallery.pick(index);
        settle();
        assert!(self.is_done.get());
    }

    /// Clicks the row with a text.
    fn press_row(&self, text: &str) {
        fn find(root: &Ref<Visual>, text: &str) -> Option<Ref<Button>> {
            root.visual_children().to_vec().iter().find_map(|child| {
                let label = child.clone().cast::<TextBlock>().filter(|label| label.text().as_deref() == Some(text));
                label.and_then(|label| label.find_ancestor_of_type::<Button>(false)).or_else(|| find(child, text))
            })
        }
        let button = find(&self.window.clone().upcast(), text).expect("the flyout has such a row");
        button.raise_event(&RoutedEventArgs::with_event(Button::click_event()));
        settle();
    }

    fn close(self) {
        self.window.set_content(None);
        self.window.close();
        drop(self.content);
        settle();
    }
}

struct Editors {
    stage: Stage<PresentationEditor>,
    shape: u32,
    picture: u32,
    table: u32,
    chart: u32,
    /// A shape of an organization chart.
    diagram: u32,
}

fn editors() -> Editors {
    let (session, control) = (session(), PresentationEditor::new());
    control.set_session(Some(&session));
    let window = window_with(control.clone(), 1200.0, 800.0);
    let emu = pixels_to_emu;
    let (shape, picture, table, chart, diagram) = session.edit(|editor| {
        let place = EmuRect::new(emu(60.0), emu(60.0), emu(300.0), emu(200.0));
        let mut shape = Shape::drawn(Geometry::preset(PresetShape::from_name("rect").unwrap()), place);
        *shape.text_mut() = TextBody::new("One\nTwo");
        let shape = editor.insert_shape("Insert Shape", shape, "Rectangle").unwrap();
        let picture = editor.insert_picture(&PICTURE.into(), "Picture", None).unwrap();
        editor.insert_table(3, 3, None, "{5C22544A-7EE6-4342-B048-85BDC9FD1C3A}");
        let table = editor.selection().single().unwrap();
        let chart = editor.insert_chart(ChartKind::ALL[0]).unwrap();
        editor.insert_diagram(LayoutKind::OrganizationChart, &[(0, "One"), (1, "Two"), (1, "Three")]);
        let node = editor.diagram_outline().unwrap()[0].id.clone();
        assert!(editor.select_diagram_node(&node));
        (shape, picture, table, chart, editor.selection().single().unwrap())
    });
    settle();
    Editors { stage: Stage { window, control, session }, shape, picture, table, chart, diagram }
}

impl Editors {
    fn select(&self, shape: u32) {
        self.stage.session.edit(|editor| editor.select(Selection::shape(shape)));
        settle();
    }

    fn open(&self, flyout: F) -> Option<Opened> {
        let is_done = Rc::new(Cell::new(false));
        let done = Rc::clone(&is_done);
        let content = self.stage.control.flyout_content(flyout, Rc::new(move || done.set(true)))?;
        let window = window_with(content.clone(), 700.0, 600.0);
        Some(Opened { content, window, is_done })
    }

    /// Opens a gallery, takes a tile and closes it.
    fn pick(&self, flyout: F, index: usize) {
        let opened = self.open(flyout).unwrap_or_else(|| panic!("{flyout:?} has nothing"));
        opened.pick(index);
        opened.close();
    }

    fn undo_name(&self) -> Option<String> {
        self.stage.session.read(|editor| editor.undo_name().map(|name| name.to_string()))
    }

    fn close(self) {
        self.stage.close();
    }
}

#[test]
fn names_and_icons_are_known() {
    for flyout in F::ALL {
        assert_eq!(F::from_name(flyout.name()), Some(*flyout));
        assert!(icon_names().any(|icon| icon == flyout.icon()), "{flyout:?} has no icon");
    }
    let without: Vec<&str> =
        EditorCommand::ALL.iter().filter(|command| command.icon().is_none()).map(|command| command.name()).collect();
    for command in ["Bold", "NewPresentation", "Group", "ShowFromStart", "InsertPicture", "ZoomIn"] {
        assert!(!without.contains(&command), "{command} has no icon");
    }
}

#[test]
fn every_flyout_has_something_for_its_selection() {
    run(|| {
        let editors = editors();
        let control = &editors.stage.control;
        for flyout in F::ALL {
            let shape = match flyout {
                F::PictureStyles | F::PictureCorrections | F::PictureColor | F::PictureTransparency => editors.picture,
                F::ResetPicture => editors.picture,
                F::DiagramLayouts | F::DiagramStyles | F::DiagramColors | F::AddNode => editors.diagram,
                F::DiagramBranch | F::ConvertDiagram => editors.diagram,
                F::ChartKinds | F::ChartElements | F::ChartLayouts => editors.chart,
                F::ChartColors | F::ChartStyles | F::ChartParts => editors.chart,
                F::TableStyles | F::CellShading | F::Borders | F::SelectCells | F::DeleteCells => editors.table,
                _ => editors.shape,
            };
            editors.select(shape);
            match flyout {
                F::Symbols => {
                    editors.stage.session.edit(|editor| {
                        editor.edit_shape(TextPlace { shape: editors.shape, cell: None }, true);
                    });
                }
                F::EquationAlphabets => {
                    editors.stage.session.edit(|editor| editor.insert_equation(None));
                }
                F::AnimationOptions | F::AnimationStart | F::AnimationTrigger => {
                    editors.pick(F::Animations, 2);
                }
                F::TransitionOptions => {
                    let push = TransitionKind::all().iter().position(|kinds| kinds.len() > 1).unwrap();
                    editors.pick(F::Transitions, push);
                }
                F::GroupShapes | F::MergeShapes => {
                    let both = Selection::shapes(vec![editors.shape, editors.picture]);
                    editors.stage.session.edit(|editor| editor.select(both));
                }
                F::InsertPlaceholder => {
                    editors.stage.session.edit(|editor| editor.show_masters(true));
                }
                F::MediaStart | F::MediaVolume => {
                    editors.stage.session.edit(|editor| editor.insert_media(&video(), "Video", None));
                }
                F::RemoveBookmark => {
                    editors.stage.session.edit(|editor| {
                        editor.insert_media(&video(), "Video", None);
                        editor.add_bookmark("", 1_000.0);
                    });
                }
                F::DeleteComments => {
                    editors.stage.session.edit(|editor| editor.add_comment("A", "A", "Text"));
                }
                _ => {}
            }
            settle();
            assert!(control.is_flyout_enabled(*flyout) || *flyout == F::PasteOptions, "{flyout:?} is off");
            let is_menu = control.flyout_menu(*flyout).is_some_and(|menu| !menu.is_empty());
            let opened = editors.open(*flyout);
            assert!(is_menu != opened.is_some(), "{flyout:?} has nothing");
            if let Some(opened) = opened {
                opened.close();
            }
            editors.stage.session.edit(|editor| editor.show_masters(false));
        }
        control.set_session(None);
        assert!(F::ALL.iter().all(|flyout| !control.is_flyout_enabled(*flyout)));
        editors.close();
    });
}

#[test]
fn a_tile_is_seen_on_the_slide_and_then_taken() {
    run(|| {
        let editors = editors();
        editors.select(editors.shape);
        let style = || {
            let read = |editor: &ferroui_presentation::edit::Editor| {
                editor.sheet().shape(editors.shape).and_then(|shape| shape.style.clone())
            };
            editors.stage.session.read(read)
        };
        let before = style();
        let steps = editors.undo_name();
        let opened = editors.open(F::ShapeStyles).unwrap();
        opened.part::<TileGallery>().preview(Some(9));
        settle();
        let seen = style();
        assert_ne!(seen, before);
        opened.part::<TileGallery>().preview(None);
        settle();
        assert_eq!((style(), editors.undo_name()), (before, steps));
        opened.pick(9);
        assert_eq!(style(), seen);
        opened.close();
        editors.stage.control.execute(EditorCommand::Undo);
        assert_ne!(style(), seen);
        editors.close();
    });
}

#[test]
fn choices_change_slides_and_their_design() {
    run(|| {
        let editors = editors();
        let session = &editors.stage.session;
        editors.pick(F::Layouts, 1);
        assert_eq!(session.read(|editor| editor.document().layout_of(&editor.sheet())), Some((0, 1)));
        editors.pick(F::NewSlide, 2);
        assert_eq!(session.read(|editor| (editor.document().slide_count(), editor.view())), (2, SheetRef::Slide(1)));
        let name = || session.read(|editor| editor.document().theme(editor.master()).name().to_owned());
        let before = name();
        // The first one is the design that the presentation has.
        editors.pick(F::Themes, 3);
        assert_ne!(name(), before);
        editors.pick(F::ThemeColors, 4);
        editors.pick(F::ThemeFonts, 2);
        editors.pick(F::Backgrounds, 3);
        editors.pick(F::Transitions, 3);
        let kind = session.read(|editor| editor.transition().kind);
        assert_eq!(kind, TransitionKind::all()[3][0]);
        editors.close();
    });
}

#[test]
fn choices_change_shapes_pictures_and_tables() {
    run(|| {
        let editors = editors();
        let session = &editors.stage.session;
        editors.select(editors.picture);
        editors.pick(F::PictureCorrections, 0);
        editors.pick(F::PictureColor, 8);
        editors.pick(F::PictureTransparency, 3);
        let effects = session
            .read(|editor| editor.sheet().shape(editors.picture).unwrap().picture_fill().unwrap().blip.effects.clone());
        assert!(effects.contains(&PictureEffect::Grayscale));
        assert!(effects.contains(&PictureEffect::Opacity(50_000)));
        assert!(effects.contains(&PictureEffect::Luminance { brightness: -40_000, contrast: -40_000 }));
        // What the picture has is the one that is marked.
        let opened = editors.open(F::PictureTransparency).unwrap();
        assert_eq!(opened.part::<TileGallery>().selected(), Some(3));
        opened.close();
        editors.pick(F::PictureTransparency, 0);

        editors.select(editors.table);
        editors.pick(F::TableStyles, 0);
        editors.select(editors.shape);
        editors.pick(F::Bullets, 2);
        editors.pick(F::TextStyles, 1);
        editors.pick(F::ShapeEffects, 3);
        let (bullet, has_shadow) = session.read(|editor| {
            let sheet = editor.sheet();
            let shape = sheet.shape(editors.shape).unwrap();
            let bullet = shape.text.as_ref().unwrap().paragraphs[0].properties.bullet.clone();
            (bullet, shape.properties.effects.as_ref().is_some_and(|effects| effects.outer_shadow.is_some()))
        });
        assert!(matches!(bullet, Some(Bullet::Character(_))) && has_shadow);

        editors.pick(F::Animations, 1);
        editors.pick(F::AddAnimation, 1);
        assert_eq!(session.read(|editor| editor.selected_effects().len()), 2);
        editors.pick(F::Animations, 0);
        assert!(session.read(|editor| editor.selected_effects().is_empty()));
        editors.close();
    });
}

/// The chart kinds of Office 2016 come after the others, and have the same choices.
#[test]
fn a_chart_becomes_one_of_office_2016() {
    run(|| {
        let editors = editors();
        let session = &editors.stage.session;
        editors.select(editors.chart);
        let others = ChartKind::ALL.len();
        for (index, kind) in ChartKind::EXTENDED.iter().enumerate() {
            editors.pick(F::ChartKinds, others + index);
            assert_eq!(session.read(|editor| editor.chart_kind(editors.chart)), Some(*kind));
            let opened = editors.open(F::ChartKinds).unwrap();
            assert_eq!(opened.part::<TileGallery>().selected(), Some(others + index));
            opened.close();
            for flyout in [F::ChartLayouts, F::ChartColors, F::ChartStyles] {
                editors.pick(flyout, 1);
            }
            for flyout in [F::ChartElements, F::ChartParts] {
                assert!(editors.stage.control.flyout_menu(flyout).is_some_and(|menu| !menu.is_empty()), "{kind:?}");
            }
            assert_eq!(session.read(|editor| editor.chart_kind(editors.chart)), Some(*kind));
            assert!(session.read(|editor| editor.chart_workbook(editors.chart).unwrap().table.is_some()), "{kind:?}");
        }
        editors.close();
    });
}

#[test]
fn shapes_tables_and_colors_are_chosen() {
    run(|| {
        let editors = editors();
        let (session, control) = (&editors.stage.session, &editors.stage.control);
        editors.select(editors.shape);
        let opened = editors.open(F::ChangeShape).unwrap();
        let gallery = opened.part::<ShapeGallery>();
        let index = (0..).find(|index| gallery.shape_at(*index).unwrap().name() == "ellipse").unwrap();
        gallery.gallery().pick(index);
        opened.close();
        let geometry = session.read(|editor| editor.sheet().shape(editors.shape).unwrap().properties.geometry.clone());
        assert_eq!(geometry, Some(Geometry::of_name("ellipse")));

        let accent = PaletteColor::Theme(SchemeColor::Slot(SchemeSlot::Accent4), 0);
        let opened = editors.open(F::ShapeFill).unwrap();
        opened.part::<ColorPalette>().pick(accent);
        opened.close();
        assert_eq!(control.last_color(F::ShapeFill), accent);
        let fill = || {
            let fill = session.read(|editor| editor.selected()[0].shape.properties.fill.clone());
            fill.and_then(|fill| if let Fill::Solid(color) = fill { PaletteColor::from_drawing(&color) } else { None })
        };
        assert_eq!(fill(), Some(accent));
        control.execute(EditorCommand::Undo);
        assert_ne!(fill(), Some(accent));
        // The button beside the palette does the same again.
        assert!(control.apply_last_color(F::ShapeFill));
        assert_eq!(fill(), Some(accent));
        assert!(!control.apply_last_color(F::Shapes));

        // A color is taken from the slide: here from the same shape, which stays as it is.
        let opened = editors.open(F::FontColor).unwrap();
        opened.press_row("Eyedropper");
        assert!(session.is_picking_color());
        let bounds = session.read(|editor| editor.selected()[0].bounds());
        let canvas = control.slide_editor().canvas();
        let at = canvas.to_canvas(Point::new(bounds.x + 12.0, bounds.center().y));
        editors.stage.click_window(canvas.translate_point(at, &editors.stage.window).unwrap(), NONE);
        assert!(!session.is_picking_color());
        let shown = session.read(|editor| {
            let context = &editor.laid().context;
            let solid = |fill: Option<Fill>| match fill {
                Some(Fill::Solid(color)) => Some(color.resolve(&context.theme_context().colors(None)).to_color()),
                _ => None,
            };
            (
                solid(editor.selected()[0].shape.properties.fill.clone()),
                solid(editor.text_format().characters.fill.clone()),
            )
        });
        assert!(shown.0.is_some() && shown.0 == shown.1, "{shown:?}");
        opened.close();

        let opened = editors.open(F::Table).unwrap();
        opened.part::<TableSizePicker>().pick(4, 2);
        opened.close();
        let size =
            session.read(|editor| editor.selected_table().map(|(_, table, _)| (table.columns.len(), table.rows.len())));
        assert_eq!(size, Some((4, 2)));
        editors.close();
    });
}

#[test]
fn flyouts_are_filled_when_they_open() {
    run(|| {
        let editors = editors();
        let control = &editors.stage.control;
        editors.select(editors.shape);
        let menu = control.flyout(F::AlignShapes);
        menu.show_at(control);
        settle();
        let items = menu.clone().cast::<MenuFlyout>().unwrap();
        assert!(items.items().count() > 8);
        menu.hide();
        let flyout = control.flyout(F::FontColor);
        flyout.show_at(control);
        settle();
        let content = || {
            let flyout = flyout.clone().cast::<ferroui_controls::Flyout>().unwrap();
            flyout.content().is_some()
        };
        assert!(content());
        flyout.hide();
        settle();
        assert!(!content());

        // What is wider than the flyouts of the theme is not scrolled sideways.
        let flyout = control.flyout(F::InsertChart);
        flyout.show_at(control);
        settle();
        let content = flyout.clone().cast::<ferroui_controls::Flyout>().unwrap().content().unwrap();
        let content = content.as_any().downcast_ref::<Ref<Control>>().unwrap().clone();
        let scroller = content.find_ancestor_of_type::<ferroui_controls::ScrollViewer>(false).unwrap();
        assert!(scroller.extent().width <= scroller.viewport().width + 0.5, "{:?}", scroller.extent());
        flyout.hide();
        editors.close();
    });
}

#[test]
fn smart_art_is_chosen_from_galleries() {
    run(|| {
        let editors = editors();
        let (control, session) = (&editors.stage.control, &editors.stage.session);
        let format = || session.read(|editor| editor.diagram_format()).unwrap();
        editors.select(editors.diagram);
        // The tiles show the colors and the styles of the graphic itself, and the slide follows them.
        for (flyout, name) in [(F::DiagramColors, "SmartArt Colors"), (F::DiagramStyles, "SmartArt Style")] {
            let before = format();
            editors.pick(flyout, 4);
            assert_ne!(format(), before);
            assert_eq!(editors.undo_name().as_deref(), Some(name));
        }
        editors.pick(F::DiagramLayouts, 0);
        assert_eq!(format().layout, Some(ferroui_controls_office::diagram_layouts()[0].1[0]));
        assert!(!control.is_flyout_enabled(F::DiagramBranch));
        // The paragraphs of a shape become the nodes of a graphic.
        editors.select(editors.shape);
        assert!(control.is_flyout_enabled(F::TextToDiagram) && !control.is_flyout_enabled(F::DiagramColors));
        editors.pick(F::TextToDiagram, 0);
        let texts = session.read(|editor| editor.diagram_outline()).unwrap();
        assert_eq!(texts.iter().map(|entry| entry.text.as_str()).collect::<Vec<_>>(), ["One", "Two"]);
        // A new graphic opens the pane for its text.
        editors.pick(F::InsertDiagram, 3);
        assert_eq!(control.pane(), Some(crate::editor::EditorPane::DiagramText));
        editors.close();
    });
}
