//! Galleries for shapes, tables and pictures.

use super::gallery::{palette, Choice, Gallery, Row};
use super::sample::{centered, inside, Samples};
use crate::canvas::{brush, pen, EditorTool};
use crate::editor::{FormatSection, PresentationEditor};
use crate::export::png_of;
use crate::flyouts::EditorFlyout;
use ferroui_base::media::{Color, DrawingContext};
use ferroui_base::{Point, Rect, Ref, Size};
use ferroui_controls::{Control, ScrollViewer, StackPanel};
use ferroui_controls_office::{PaletteColor, ShapeGallery, TableSizePicker, TileLabels};
use ferroui_drawingml::color::{DrawingColor, SchemeColor, SchemeSlot, TransformKind};
use ferroui_drawingml::effect::Effects;
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::geometry::{PresetShape, ShapeCategory};
use ferroui_drawingml::line::{ArrowKind, DashKind, Line, LineDash, LineEnd};
use ferroui_drawingml::looks::{bevel_presets, EffectGroup, EffectPreset, PictureLook, CAMERAS};
use ferroui_drawingml::picture::{Blip, PictureEffect, PictureFill};
use ferroui_drawingml::properties::{Geometry, ShapeProperties, ShapeStyle, StyleEffect};
use ferroui_drawingml::table::{BuiltInStyle, Table};
use ferroui_drawingml::text::{
    BodyProperties, CharacterProperties, ParagraphProperties, TextAlignment, TextAnchor, TextBody,
};
use ferroui_drawingml::three_d::{Scene3D, Shape3D};
use ferroui_drawingml::transform::EmuRect;
use ferroui_drawingml::xml::Named as _;
use ferroui_openxml::units::{pixels_to_emu, EMU_PER_POINT};
use ferroui_presentation::edit::Editor;
use ferroui_presentation::model::{Shape, ShapeContent, SheetRef};
use ferroui_presentation::show::LinkAction;
use std::rc::Rc;
use std::sync::Arc;

/// A shape with a short text, as the galleries show their styles on it.
fn sample_shape(geometry: Geometry, area: Size, margin: f64, text: &str, points: i32) -> Shape {
    let mut shape = Shape::drawn(geometry, inside(area, margin));
    if let Some(body) = &mut shape.text {
        let body = Arc::make_mut(body);
        body.set_text(text);
        let range = body.all();
        body.change_characters(range, |characters| characters.size = Some(points * 100));
        let insets = BodyProperties {
            left: Some(0),
            right: Some(0),
            top: Some(0),
            bottom: Some(0),
            ..BodyProperties::clone(&body.properties)
        };
        body.properties = Arc::new(insets);
    }
    shape
}

fn first_shape(editor: &Editor) -> Option<Rc<ferroui_presentation::render::LaidShape>> {
    editor.selected().into_iter().next()
}

/// What the shapes of the gallery do: draw a new one, or give the selected ones another outline.
pub(super) fn shape_picker(editor: &PresentationEditor, changes: bool, done: &Rc<dyn Fn()>) -> Ref<Control> {
    let shapes = ShapeGallery::new();
    if changes {
        let categories: Vec<ShapeCategory> =
            ShapeCategory::all().filter(|category| !matches!(category, ShapeCategory::ActionButtons)).collect();
        shapes.set_categories(&categories);
        let gallery = shapes.gallery();
        let (weak, own) = (editor.to_ref().downgrade(), shapes.downgrade());
        gallery
            .previewed(move |index| {
                let Some(session) = weak.upgrade().and_then(|editor| editor.session()) else { return };
                match index.zip(own.upgrade()).and_then(|(index, shapes)| shapes.shape_at(index)) {
                    Some(shape) => session.preview(Some(&|editor: &mut Editor| {
                        editor.change_geometry(&Geometry::preset(shape));
                    })),
                    None => session.preview(None),
                }
            })
            .detach();
    }
    let (weak, close) = (editor.to_ref().downgrade(), Rc::clone(done));
    shapes
        .picked(move |shape: PresetShape| {
            let Some(editor) = weak.upgrade() else { return };
            close();
            if changes {
                if let Some(session) = editor.session() {
                    session.edit(|editor| editor.change_geometry(&Geometry::preset(shape)));
                }
            } else {
                editor.canvas().set_tool(tool_for(shape));
            }
            editor.focus_slide();
        })
        .detach();
    let scroll = ScrollViewer::new();
    scroll.set_max_height(460.0);
    scroll.set_content(Some(Rc::new(shapes)));
    let stack = StackPanel::new();
    stack.children().add(scroll);
    if !changes {
        use crate::commands::EditorCommand as C;
        let commands = [C::Line, C::Arrow, C::ElbowConnector, C::CurvedConnector, C::Curve, C::Freeform, C::Scribble];
        super::gallery::add_rows(&stack, commands.map(Row::Command).into(), editor, done);
    }
    stack.upcast()
}

/// A button of the gallery does already what it stands for.
fn tool_for(shape: PresetShape) -> EditorTool {
    let action = match shape.name() {
        "actionButtonBackPrevious" => LinkAction::Previous,
        "actionButtonForwardNext" => LinkAction::Next,
        "actionButtonBeginning" | "actionButtonHome" => LinkAction::First,
        "actionButtonEnd" => LinkAction::Last,
        "actionButtonReturn" => LinkAction::LastViewed,
        _ => return EditorTool::Shape(shape),
    };
    EditorTool::ActionButton(shape, action)
}

pub(super) fn style_gallery(editor: &PresentationEditor) -> Option<Gallery> {
    editor.session()?.read(|editor| {
        let area = Size::new(66.0, 44.0);
        let is_line = first_shape(editor).is_some_and(|laid| laid.shape.content == ShapeContent::Connector);
        let current = first_shape(editor).and_then(|laid| laid.shape.style.clone());
        let mut styles = Vec::new();
        let weights = [1, 2, 3];
        let count = if is_line { weights.len() } else { StyleEffect::ALL.len() };
        for index in 0..count {
            for color in ShapeStyle::COLORS {
                let line = ShapeStyle::of_line(weights[index.min(2)], color);
                let effect = StyleEffect::ALL[index];
                let style = if is_line { line.clone() } else { ShapeStyle::of_gallery(effect, color) };
                let name = match is_line {
                    true => format!("Line {}: {}", weights[index], PaletteColor::Theme(color, 0).name()),
                    false => format!("{}: {}", effect.name(), PaletteColor::Theme(color, 0).name()),
                };
                styles.push((name, style, line));
            }
        }
        let seen: Vec<ShapeStyle> = styles.iter().map(|(_, style, _)| style.clone()).collect();
        let samples = Samples::new(editor, area, move |_, _| {
            let sample = |style: ShapeStyle| {
                let mut shape = match is_line {
                    true => {
                        let middle = EmuRect::new(
                            pixels_to_emu(8.0),
                            pixels_to_emu(area.height / 2.0),
                            pixels_to_emu(area.width - 16.0),
                            0,
                        );
                        Shape::drawn_line(
                            Geometry::of_name("line"),
                            ferroui_drawingml::transform::Transform2D::new(middle),
                        )
                    }
                    false => sample_shape(Geometry::of_name("roundRect"), area, 6.0, "Abc", 11),
                };
                shape.style = Some(Arc::new(style));
                shape
            };
            seen.into_iter().map(sample).collect()
        });
        let selected = styles.iter().position(|(_, style, _)| current.as_deref() == Some(style));
        let choices = styles.into_iter().enumerate().map(|(index, (name, style, line))| {
            Choice::new(name, samples.tile(index), move |editor: &mut Editor| {
                editor.set_style(&style, &line);
            })
        });
        let gallery = Gallery::new((area.width + 4.0, area.height + 4.0), 7).part("Theme Styles", choices.collect());
        Some(gallery.selected(selected))
    })
}

/// Shapes with an effect of a group.
fn effect_choices(editor: &Editor, group: EffectGroup, area: Size) -> (Vec<Choice>, Option<usize>) {
    let presets = EffectPreset::all(group);
    let now = editor.look().and_then(|look| look.effects.as_ref().map(|effects| effects.value.clone()));
    let selected = presets.iter().position(|preset| preset.is_of(now.as_deref().unwrap_or(&Effects::default())));
    let seen = presets.clone();
    let samples = Samples::new(editor, area, move |_, _| {
        let sample = |preset: &EffectPreset| {
            let mut shape = sample_shape(Geometry::of_name("roundRect"), area, area.height * 0.26, "", 8);
            let mut effects = Effects::default();
            preset.apply(&mut effects);
            shape.properties_mut().effects = Some(Arc::new(effects));
            shape
        };
        seen.iter().map(sample).collect()
    });
    let choices = presets.into_iter().enumerate().map(|(index, preset)| {
        Choice::new(preset.name.clone(), samples.tile(index), move |editor: &mut Editor| {
            editor.change_effects(|effects| preset.apply(effects));
        })
    });
    (choices.collect(), selected)
}

fn set_bevel(editor: &mut Editor, bevel: Option<ferroui_drawingml::three_d::Bevel>) {
    editor.change_shapes("Bevel", |shape, laid| {
        let mut solid = laid.appearance.shape.as_deref().cloned().unwrap_or_default();
        solid.top_bevel = bevel;
        let scene = laid.appearance.scene.clone().unwrap_or_else(|| Arc::new(Scene3D::default()));
        let properties: &mut ShapeProperties = shape.properties_mut();
        (properties.shape, properties.scene) = (Some(Arc::new(solid)), Some(scene));
    });
}

fn set_camera(editor: &mut Editor, camera: &str) {
    editor.change_shapes("3-D Rotation", |shape, laid| {
        let mut scene = laid.appearance.scene.as_deref().cloned().unwrap_or_default();
        (scene.camera, scene.rotation, scene.field_of_view) = (camera.into(), None, None);
        shape.properties_mut().scene = Some(Arc::new(scene));
    });
}

pub(super) fn effect_gallery(editor: &PresentationEditor) -> Option<Gallery> {
    let session = editor.session()?;
    session.read(|editor| {
        let area = Size::new(72.0, 60.0);
        let mut gallery = Gallery::new((52.0, 44.0), 7);
        let groups = [
            ("Shadow", EffectGroup::Shadow),
            ("Reflection", EffectGroup::Reflection),
            ("Glow", EffectGroup::Glow),
            ("Soft Edges", EffectGroup::SoftEdges),
        ];
        for (title, group) in groups {
            gallery = gallery.part(title, effect_choices(editor, group, area).0);
        }
        let solid = move |change: &dyn Fn(&mut ShapeProperties)| {
            let mut shape = sample_shape(Geometry::of_name("roundRect"), area, area.height * 0.2, "", 8);
            change(shape.properties_mut());
            shape
        };
        let bevels = bevel_presets();
        let samples = Samples::new(editor, area, move |_, _| {
            let none = solid(&|_| {});
            let all = bevels.iter().map(|(_, bevel)| {
                solid(&|properties| {
                    properties.shape = Some(Arc::new(Shape3D { top_bevel: Some(*bevel), ..Shape3D::default() }));
                    properties.scene = Some(Arc::default());
                })
            });
            std::iter::once(none).chain(all).collect()
        });
        let none = Choice::new("No Bevel", samples.tile(0), |editor: &mut Editor| set_bevel(editor, None));
        let all = bevels.into_iter().enumerate().map(|(index, (name, bevel))| {
            Choice::new(name, samples.tile(index + 1), move |editor: &mut Editor| set_bevel(editor, Some(bevel)))
        });
        gallery = gallery.part("Bevel", std::iter::once(none).chain(all).collect());
        let samples = Samples::new(editor, area, move |_, _| {
            let all = CAMERAS.iter().map(|(camera, _)| {
                solid(&|properties| {
                    let scene = Scene3D { camera: (*camera).into(), ..Scene3D::default() };
                    properties.scene = Some(Arc::new(scene));
                })
            });
            all.collect()
        });
        let all = CAMERAS.iter().enumerate().map(|(index, (camera, name))| {
            Choice::new(*name, samples.tile(index), move |editor: &mut Editor| set_camera(editor, camera))
        });
        gallery = gallery.part("3-D Rotation", all.collect());
        let options = |editor: &PresentationEditor| {
            editor.show_format(FormatSection::Shadow);
        };
        Some(gallery.row("More Options…", "FormatPane", true, options))
    })
}

/// The color of a fill for a palette.
fn color_of(fill: Option<&Fill>) -> Option<PaletteColor> {
    match fill? {
        Fill::None => Some(PaletteColor::None),
        Fill::Solid(color) => PaletteColor::from_drawing(color),
        _ => None,
    }
}

pub(super) fn set_fill_color(editor: &mut Editor, color: PaletteColor) {
    editor.set_fill(&color.to_drawing().map_or(Fill::None, Fill::Solid));
}

pub(super) fn set_line_color(editor: &mut Editor, color: PaletteColor) {
    editor.change_line(|line| line.fill = Some(color.to_drawing().map_or(Fill::None, Fill::Solid)));
}

pub(super) fn set_cell_color(editor: &mut Editor, color: PaletteColor) {
    editor.shade_cells(&color.to_drawing().map_or(Fill::None, Fill::Solid));
}

fn to_fill(editor: &PresentationEditor) {
    editor.show_format(FormatSection::Fill);
}

fn to_line(editor: &PresentationEditor) {
    editor.show_format(FormatSection::Line);
}

pub(super) fn fill_palette(editor: &PresentationEditor, done: &Rc<dyn Fn()>) -> Option<Ref<Control>> {
    let selected = editor.session()?.read(|editor| color_of(editor.look()?.fill.as_ref().map(|fill| &fill.value)));
    let remember = |editor: &PresentationEditor, color| editor.remember_choice(EditorFlyout::ShapeFill, color);
    let palette = palette(editor, Some("No Fill"), selected, done, set_fill_color, remember);
    let stack = StackPanel::new();
    stack.children().add(palette);
    let rows = vec![
        Row::Other(
            "Picture…".into(),
            "InsertPicture",
            true,
            Rc::new(|editor| {
                editor.fill_with_picture_file();
            }),
        ),
        Row::Other("Gradient, Pattern and More…".into(), "FormatPane", true, Rc::new(to_fill)),
    ];
    super::gallery::add_rows(&stack, rows, editor, done);
    Some(stack.upcast())
}

pub(super) fn cell_palette(editor: &PresentationEditor, done: &Rc<dyn Fn()>) -> Option<Ref<Control>> {
    editor.session()?;
    let remember = |editor: &PresentationEditor, color| editor.remember_choice(EditorFlyout::CellShading, color);
    Some(palette(editor, Some("No Fill"), None, done, set_cell_color, remember).upcast())
}

/// A line across a tile.
fn line_tile(line: impl Fn(&mut DrawingContext, Rect) + 'static) -> ferroui_controls_office::DrawTile {
    Rc::new(move |context: &mut DrawingContext, rect: Rect| {
        context.draw_rectangle(Some(&brush(0xFFFF_FFFF)), None, rect.inflate(-1.0), 2.0, 2.0, &Default::default());
        line(context, rect);
    })
}

const INK: u32 = 0xFF30_3030;

pub(super) fn outline_flyout(editor: &PresentationEditor, done: &Rc<dyn Fn()>) -> Option<Ref<Control>> {
    let (line, has_ends) = editor.session()?.read(|editor| {
        let line = editor.look().and_then(|look| look.line.as_ref().map(|line| Line::clone(&line.value)));
        let is_open =
            |laid: &Rc<ferroui_presentation::render::LaidShape>| laid.shape.content == ShapeContent::Connector;
        (line.unwrap_or_default(), first_shape(editor).is_some_and(|laid| is_open(&laid)))
    });
    let remember = |editor: &PresentationEditor, color| editor.remember_choice(EditorFlyout::ShapeOutline, color);
    let palette = palette(editor, Some("No Outline"), color_of(line.fill.as_ref()), done, set_line_color, remember);
    let stack = StackPanel::new();
    stack.set_spacing(4.0);
    stack.children().add(palette);
    const WEIGHTS: [f64; 9] = [0.25, 0.5, 0.75, 1.0, 1.5, 2.25, 3.0, 4.5, 6.0];
    let weights = WEIGHTS.iter().map(|points| {
        let points = *points;
        let draw = line_tile(move |context, rect| {
            let y = rect.y + rect.height / 2.0;
            let pen = pen(INK, points * 96.0 / 72.0);
            context.draw_line(&pen, Point::new(rect.x + 5.0, y), Point::new(rect.right() - 5.0, y));
        });
        Choice::new(format!("{points} pt"), draw, move |editor: &mut Editor| {
            editor.change_line(|line| {
                line.width = Some((points * EMU_PER_POINT as f64) as i64);
                if line.fill.is_none() || line.fill == Some(Fill::None) {
                    line.fill = Some(Fill::Solid(DrawingColor::scheme(SchemeColor::Slot(SchemeSlot::Accent1))));
                }
            });
        })
    });
    const DASHES: [(&str, DashKind); 8] = [
        ("Solid", DashKind::Solid),
        ("Round Dot", DashKind::SystemDot),
        ("Square Dot", DashKind::SystemDash),
        ("Dash", DashKind::Dash),
        ("Dash Dot", DashKind::DashDot),
        ("Long Dash", DashKind::LongDash),
        ("Long Dash Dot", DashKind::LongDashDot),
        ("Long Dash Dot Dot", DashKind::LongDashDotDot),
    ];
    let dashes = DASHES.iter().map(|(name, kind)| {
        let kind = *kind;
        let draw = line_tile(move |context, rect| {
            let y = rect.y + rect.height / 2.0;
            let pattern = kind.pattern();
            let (mut x, mut index) = (rect.x + 5.0, 0);
            let pen = pen(INK, 2.0);
            while x < rect.right() - 5.0 {
                let length = pattern.get(index % pattern.len().max(1)).map_or(rect.width, |length| length * 2.0);
                if index % 2 == 0 {
                    let end = (x + length).min(rect.right() - 5.0);
                    context.draw_line(&pen, Point::new(x, y), Point::new(end, y));
                }
                (x, index) = (x + length, index + 1);
            }
        });
        Choice::new(*name, draw, move |editor: &mut Editor| {
            editor.change_line(|line| line.dash = Some(LineDash::Preset(kind)));
        })
    });
    let mut gallery = Gallery::new((38.0, 24.0), 5).part("Weight", weights.collect()).part("Dashes", dashes.collect());
    if has_ends {
        const ENDS: [(&str, ArrowKind, ArrowKind); 8] = [
            ("No Arrow", ArrowKind::None, ArrowKind::None),
            ("Arrow at the End", ArrowKind::None, ArrowKind::Triangle),
            ("Arrow at the Start", ArrowKind::Triangle, ArrowKind::None),
            ("Arrows at Both Ends", ArrowKind::Triangle, ArrowKind::Triangle),
            ("Open Arrow at the End", ArrowKind::None, ArrowKind::Arrow),
            ("Open Arrows at Both Ends", ArrowKind::Arrow, ArrowKind::Arrow),
            ("From a Dot to an Arrow", ArrowKind::Oval, ArrowKind::Triangle),
            ("Dots at Both Ends", ArrowKind::Oval, ArrowKind::Oval),
        ];
        let arrows = ENDS.iter().map(|(name, head, tail)| {
            let (head, tail) = (*head, *tail);
            let draw = line_tile(move |context, rect| {
                let y = rect.y + rect.height / 2.0;
                let (left, right) = (rect.x + 6.0, rect.right() - 6.0);
                let pen = pen(INK, 1.5);
                context.draw_line(&pen, Point::new(left, y), Point::new(right, y));
                for (kind, x, toward) in [(head, left, 1.0), (tail, right, -1.0)] {
                    match kind {
                        ArrowKind::None => {}
                        ArrowKind::Oval => {
                            let dot = Rect::new(x - 3.0, y - 3.0, 6.0, 6.0);
                            context.draw_rectangle(Some(&brush(INK)), None, dot, 3.0, 3.0, &Default::default());
                        }
                        _ => {
                            for side in [-4.0, 4.0] {
                                context.draw_line(&pen, Point::new(x, y), Point::new(x + toward * 6.0, y + side));
                            }
                        }
                    }
                }
            });
            Choice::new(*name, draw, move |editor: &mut Editor| {
                editor.change_line(|line| {
                    let end = |kind| Some(LineEnd::new(kind));
                    (line.head, line.tail) = (end(head), end(tail));
                });
            })
        });
        gallery = gallery.part("Arrows", arrows.collect());
    }
    gallery.spacing = 2.0;
    stack.children().add(gallery.row("More Lines…", "FormatPane", true, to_line).control(editor, done));
    Some(stack.upcast())
}

/// The size of the picture of a table with its five rows and columns.
const TABLE: Size = Size { width: 132.0, height: 96.0 };

fn sample_table(style: &str) -> Shape {
    let mut table = Table::new(5, 5, pixels_to_emu(TABLE.width - 8.0), style);
    // A dash in every cell: a style can be without lines and colors.
    let mut text = TextBody::new("\u{2014}");
    let small = CharacterProperties { size: Some(600), ..CharacterProperties::default() };
    text.format_characters(text.all(), &small);
    for paragraph in &mut text.paragraphs {
        let centered = ParagraphProperties { alignment: Some(TextAlignment::Center), ..Default::default() };
        Arc::make_mut(paragraph).properties = Arc::new(centered);
    }
    let text = Arc::new(text);
    for row in &mut table.rows {
        let row = Arc::make_mut(row);
        row.height = pixels_to_emu((TABLE.height - 8.0) / 5.0);
        for cell in &mut row.cells {
            let cell = Arc::make_mut(cell);
            cell.text = Some(Arc::clone(&text));
            let mut properties = cell.properties.as_deref().cloned().unwrap_or_default();
            (properties.top, properties.bottom) = (Some(0), Some(0));
            properties.anchor = Some(TextAnchor::Center);
            cell.properties = Some(Arc::new(properties));
        }
    }
    Shape::table(table, pixels_to_emu(4.0), pixels_to_emu(4.0))
}

pub(super) fn table_style_gallery(editor: &PresentationEditor) -> Option<Gallery> {
    editor.session()?.read(|editor| {
        let styles = BuiltInStyle::all();
        let current = editor.selected_table().and_then(|(_, table, _)| table.properties.style.clone());
        let selected = current.and_then(|id| styles.iter().position(|style| style.id == &*id));
        let samples = Samples::new(editor, TABLE, |document, _| {
            styles.iter().for_each(|style| document.ensure_table_style(style.id));
            styles.iter().map(|style| sample_table(style.id)).collect()
        });
        let choices = styles.iter().enumerate().map(|(index, style)| {
            Choice::new(style.name(), samples.tile(index), |editor: &mut Editor| {
                editor.set_table_style(style.id, false);
            })
        });
        let gallery = Gallery::new((68.0, 50.0), 7).part("", choices.collect()).selected(selected);
        Some(gallery.rows(&[crate::commands::EditorCommand::ClearTable]))
    })
}

const SPREADSHEET: &str = "A workbook in the slide, with the cells under it";
/// The style of new tables.
const NEW_TABLE: &str = "{5C22544A-7EE6-4342-B048-85BDC9FD1C3A}";

pub(super) fn table_picker(editor: &PresentationEditor, done: &Rc<dyn Fn()>) -> Ref<Control> {
    let picker = TableSizePicker::new();
    let weak = editor.to_ref().downgrade();
    picker
        .previewed(move |size| {
            let Some(session) = weak.upgrade().and_then(|editor| editor.session()) else { return };
            match size {
                Some((columns, rows)) => session.preview(Some(&|editor: &mut Editor| {
                    editor.insert_table(rows, columns, None, NEW_TABLE);
                })),
                None => session.preview(None),
            }
        })
        .detach();
    let (weak, done) = (editor.to_ref().downgrade(), Rc::clone(done));
    let close = Rc::clone(&done);
    picker
        .picked(move |columns, rows| {
            let Some(editor) = weak.upgrade() else { return };
            let Some(session) = editor.session() else { return };
            done();
            session.edit(|editor| editor.insert_table(rows, columns, None, NEW_TABLE));
            editor.focus_slide();
        })
        .detach();
    let sheet = crate::panes::flat_button(crate::commands::EditorCommand::InsertSpreadsheet.label(), SPREADSHEET);
    let weak = editor.to_ref().downgrade();
    sheet.click(move |_, _| {
        close();
        if let Some(editor) = weak.upgrade() {
            editor.execute(crate::commands::EditorCommand::InsertSpreadsheet);
        }
    });
    let content = StackPanel::new();
    content.set_spacing(6.0);
    content.children().add(picker);
    content.children().add(sheet);
    content.upcast()
}

/// A change of a sample.
type ChangeShape = Box<dyn Fn(&mut Shape)>;

/// Samples of the selected picture, each changed in another way. They are made of a small copy of
/// it, so that effects are quick to draw.
fn picture_samples(editor: &Editor, area: Size, margin: f64, changes: Vec<ChangeShape>) -> Option<Rc<Samples>> {
    let laid = editor.selected().into_iter().find(|laid| laid.shape.picture_fill().is_some())?;
    let bounds = laid.transform.bounds;
    let size = (bounds.width.max(1), bounds.height.max(1));
    let scale = (180.0 / size.0 as f64).min(135.0 / size.1 as f64);
    let small = Size::new(size.0 as f64 * scale, size.1 as f64 * scale);
    let copy = Samples::new(editor, small, move |_, _| {
        let mut shape = Shape::clone(&laid.shape);
        *shape.properties_mut() =
            ShapeProperties { geometry: Some(Geometry::rectangle()), ..ShapeProperties::default() };
        shape.style = None;
        if let ShapeContent::Picture(fill) = &mut shape.content {
            Arc::make_mut(fill).blip.effects.clear();
        }
        centered(&mut shape, size, small, 0.0);
        vec![shape]
    });
    Some(Samples::new(editor, area, move |document, view: SheetRef| {
        let clear = Color::from_argb(0, 255, 255, 255);
        let data = png_of(Rect::from_size(small), 1.0, clear, |target| {
            copy.sheet().shapes.iter().for_each(|laid| copy.renderer.draw_laid(laid, target));
        });
        let uri = document.add_media(data.unwrap_or_default(), "png", "image/png");
        let relate = |sheet: &mut ferroui_presentation::model::Sheet| sheet.relate(ferroui_openxml::rel::IMAGE, &uri);
        let embed = document.change_sheet(view, relate);
        let sample = |change: &ChangeShape| {
            let blip = Blip { embed: embed.clone(), ..Blip::default() };
            let mut shape = Shape::picture(blip, inside(area, margin));
            centered(&mut shape, size, area, margin);
            change(&mut shape);
            shape
        };
        changes.iter().map(sample).collect()
    }))
}

pub(super) fn picture_style_gallery(editor: &PresentationEditor) -> Option<Gallery> {
    editor.session()?.read(|editor| {
        let looks = PictureLook::all();
        let apply = |look: &'static PictureLook| -> ChangeShape {
            Box::new(|shape: &mut Shape| look.apply(shape.properties_mut()))
        };
        let samples = picture_samples(editor, Size::new(232.0, 184.0), 30.0, looks.iter().map(apply).collect())?;
        let choices = looks.iter().enumerate().map(|(index, look)| {
            Choice::new(look.name, samples.tile(index), move |editor: &mut Editor| {
                editor.change_shapes("Picture Style", |shape, laid| {
                    if laid.shape.picture_fill().is_some() {
                        look.apply(shape.properties_mut());
                    }
                });
            })
        });
        Some(Gallery::new((82.0, 66.0), 6).part("", choices.collect()))
    })
}

/// A way to change the image itself.
type PictureChange = (String, Rc<dyn Fn(&mut PictureFill)>);

fn picture_gallery(
    editor: &PresentationEditor,
    parts: Vec<(&str, Vec<PictureChange>)>,
    columns: i32,
) -> Option<Gallery> {
    editor.session()?.read(|editor| {
        let apply = |(_, change): &PictureChange| -> ChangeShape {
            let change = Rc::clone(change);
            Box::new(move |shape: &mut Shape| {
                if let ShapeContent::Picture(fill) = &mut shape.content {
                    change(Arc::make_mut(fill));
                }
            })
        };
        let changes = parts.iter().flat_map(|(_, changes)| changes).map(apply).collect();
        let samples = picture_samples(editor, Size::new(128.0, 96.0), 3.0, changes)?;
        // The one that the picture has now.
        let now = editor.selected().into_iter().find_map(|laid| laid.shape.picture_fill().cloned());
        let is_now = |change: &PictureChange| {
            now.as_ref().is_some_and(|now| {
                let mut changed = PictureFill::clone(now);
                (change.1)(&mut changed);
                changed.blip.effects == now.blip.effects
            })
        };
        let selected = parts.iter().flat_map(|(_, changes)| changes).position(is_now);
        let (mut gallery, mut index) = (Gallery::new((72.0, 54.0), columns), 0);
        for (title, changes) in parts {
            let choices = changes.into_iter().map(|(name, change)| {
                let draw = samples.tile(index);
                index += 1;
                Choice::new(name, draw, move |editor: &mut Editor| {
                    editor.change_pictures("Picture", |fill| change(fill));
                })
            });
            gallery = gallery.part(title, choices.collect());
        }
        let options = |editor: &PresentationEditor| {
            editor.show_format(FormatSection::Picture);
        };
        Some(gallery.selected(selected).row("Picture Options…", "FormatPane", true, options))
    })
}

/// Puts an effect in the place of those of its kind; `None` only takes them away.
fn with_effect(
    fill: &mut PictureFill,
    is_kind: impl Fn(&PictureEffect) -> bool,
    effect: impl IntoIterator<Item = PictureEffect>,
) {
    fill.blip.effects.retain(|effect| !is_kind(effect));
    fill.blip.effects.extend(effect);
}

pub(super) fn correction_gallery(editor: &PresentationEditor) -> Option<Gallery> {
    let mut changes: Vec<PictureChange> = Vec::new();
    for contrast in [-40, -20, 0, 20, 40] {
        for brightness in [-40, -20, 0, 20, 40] {
            let name = format!("Brightness: {brightness:+}% Contrast: {contrast:+}%").replace("+0%", "0%");
            changes.push((
                name,
                Rc::new(move |fill| {
                    let effect =
                        PictureEffect::Luminance { brightness: brightness * 1_000, contrast: contrast * 1_000 };
                    let effect = ((brightness, contrast) != (0, 0)).then_some(effect);
                    with_effect(fill, |effect| matches!(effect, PictureEffect::Luminance { .. }), effect);
                }),
            ));
        }
    }
    picture_gallery(editor, vec![("Brightness/Contrast", changes)], 5)
}

pub(super) fn recolor_gallery(editor: &PresentationEditor) -> Option<Gallery> {
    fn is_recolored(effect: &PictureEffect) -> bool {
        use PictureEffect as E;
        matches!(effect, E::Grayscale | E::BlackAndWhite(_) | E::Duotone(..) | E::ColorReplace(_))
    }
    let recolor = |name: &str, effect: Option<PictureEffect>| -> PictureChange {
        (name.to_owned(), Rc::new(move |fill| with_effect(fill, is_recolored, effect.clone())))
    };
    let saturation = [0, 33, 66, 100, 200, 300, 400].map(|percent: i32| -> PictureChange {
        let change = move |fill: &mut PictureFill| {
            let effect = PictureEffect::Hsl { hue: 0, saturation: (percent - 100) * 1_000, luminance: 0 };
            let effect = (percent != 100).then_some(effect);
            with_effect(fill, |effect| matches!(effect, PictureEffect::Hsl { .. }), effect);
        };
        (format!("Saturation: {percent}%"), Rc::new(change))
    });
    const ACCENTS: [(SchemeSlot, &str); 6] = [
        (SchemeSlot::Accent1, "Accent 1"),
        (SchemeSlot::Accent2, "Accent 2"),
        (SchemeSlot::Accent3, "Accent 3"),
        (SchemeSlot::Accent4, "Accent 4"),
        (SchemeSlot::Accent5, "Accent 5"),
        (SchemeSlot::Accent6, "Accent 6"),
    ];
    let (black, white) = (DrawingColor::rgb(0), DrawingColor::rgb(0xFF_FFFF));
    let scheme = |slot| DrawingColor::scheme(SchemeColor::Slot(slot));
    let mut colors = vec![
        recolor("No Recolor", None),
        recolor("Grayscale", Some(PictureEffect::Grayscale)),
        recolor("Sepia", Some(PictureEffect::Duotone(DrawingColor::rgb(0x2B_1D0E), DrawingColor::rgb(0xF6_E7C8)))),
        recolor("Washout", Some(PictureEffect::Duotone(DrawingColor::rgb(0x9A_9A9A), white.clone()))),
        recolor("Black and White: 25%", Some(PictureEffect::BlackAndWhite(25_000))),
        recolor("Black and White: 50%", Some(PictureEffect::BlackAndWhite(50_000))),
        recolor("Black and White: 75%", Some(PictureEffect::BlackAndWhite(75_000))),
    ];
    for (slot, name) in ACCENTS {
        let light = scheme(slot).with(TransformKind::Tint, 45_000);
        colors.push(recolor(&format!("{name}, Dark"), Some(PictureEffect::Duotone(black.clone(), light))));
    }
    for (slot, name) in ACCENTS {
        let dark = scheme(slot).with(TransformKind::Shade, 45_000);
        colors.push(recolor(&format!("{name}, Light"), Some(PictureEffect::Duotone(dark, white.clone()))));
    }
    picture_gallery(editor, vec![("Color Saturation", saturation.into()), ("Recolor", colors)], 7)
}

pub(super) fn transparency_gallery(editor: &PresentationEditor) -> Option<Gallery> {
    let changes = [0, 15, 30, 50, 65, 80, 95].map(|percent: i32| -> PictureChange {
        let change = move |fill: &mut PictureFill| {
            let effect = (percent > 0).then_some(PictureEffect::Opacity((100 - percent) * 1_000));
            with_effect(fill, |effect| matches!(effect, PictureEffect::Opacity(_)), effect);
        };
        (format!("Transparency: {percent}%"), Rc::new(change))
    });
    let gallery = picture_gallery(editor, vec![("", changes.into())], 7)?;
    Some(gallery.labels(TileLabels::None))
}
