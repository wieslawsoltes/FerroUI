//! Galleries for shapes, pictures and charts.

use super::gallery::{add_rows, palette, Choice, Gallery, Row};
use super::sample::{drawing_of, DrawingSamples};
use super::EditorFlyout;
use crate::charts::{chart_of, kind_of, object_of, with_chart_changed};
use crate::editor::menus::Entry;
use crate::editor::objects::{ObjectScope, Objects};
use crate::editor::SpreadsheetEditor;
use crate::objects::{change_drawing, each_shape, look_of, markup_of, on_look, on_properties, Change};
use crate::util::{brush, pen};
use ferroui_base::media::DrawingContext;
use ferroui_base::{Point, Rect, Ref};
use ferroui_controls::{Control, ScrollViewer, StackPanel};
use ferroui_controls_office::{
    chart_colors, chart_elements, chart_families, chart_layouts, chart_part_name, chart_styles, colors_tile,
    extended_chart_families, sample_chart,
};
use ferroui_controls_office::{ChartChoice, DrawTile, PaletteColor, ShapeGallery};
use ferroui_drawingml::color::{DrawingColor, SchemeColor, SchemeSlot};
use ferroui_drawingml::effect::Effects;
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::geometry::ShapeCategory;
use ferroui_drawingml::line::{ArrowKind, DashKind, LineDash, LineEnd};
use ferroui_drawingml::looks::{bevel_presets, EffectGroup, EffectPreset, PictureLook, CAMERAS};
use ferroui_drawingml::picture::{Blip, PictureEffect, PictureFill};
use ferroui_drawingml::properties::{edit, Geometry, ShapeStyle, StyleEffect};
use ferroui_drawingml::three_d::Bevel;
use ferroui_drawingml::xml::{set_child, Named as _};
use ferroui_openxml::units::EMU_PER_POINT;
use ferroui_openxml::{Element, Ns};
use ferroui_openxml_charts::edit::ChartEditor;
use ferroui_openxml_charts::pivot::{can_show_table, names_of};
use ferroui_openxml_charts::{ChartColors, ChartFamily, ChartKind, ChartSpace, Defaults, Part};
use ferroui_spreadsheet_core::drawing::{Drawing, DrawingContent};
use ferroui_spreadsheet_core::{EditError, RangeRef, SheetId, Workbook};
use ferroui_spreadsheet_xlsx::DrawingObject;
use std::rc::Rc;
use std::sync::Arc;

type Result<T = ()> = std::result::Result<T, EditError>;
/// A change of the selected drawings, as a gallery makes it.
fn run(ids: &Rc<[u32]>, change: Change) -> impl Fn(&mut Workbook, SheetId, &[RangeRef]) -> Result + 'static {
    let ids = Rc::clone(ids);
    move |workbook: &mut Workbook, sheet, _: &[RangeRef]| {
        workbook.change_drawings(sheet, &ids, |drawing| change_drawing(drawing, &*change))
    }
}

/// The selected drawings: their numbers, and the first of them that is not a chart.
fn selected(editor: &SpreadsheetEditor) -> Option<(Rc<[u32]>, Option<Drawing>)> {
    let ids: Rc<[u32]> = editor.grid().selected_drawings().into();
    let first = editor.session()?.read_sheet(|_, sheet| {
        let own = sheet.drawings.iter().filter(|drawing| ids.contains(&drawing.id));
        own.clone().find(|drawing| !crate::charts::is_chart(drawing)).cloned()
    })?;
    (!ids.is_empty()).then_some((ids, first))
}

// Shapes

/// The shapes to draw, or for the selected ones to become.
pub(super) fn shape_picker(editor: &SpreadsheetEditor, changes: bool, done: &Rc<dyn Fn()>) -> Option<Ref<Control>> {
    let shapes = ShapeGallery::new();
    let mut categories: Vec<ShapeCategory> = ShapeCategory::all().collect();
    categories.retain(|category| !matches!(category, ShapeCategory::ActionButtons));
    shapes.set_categories(&categories);
    let set = |ids: &Rc<[u32]>, shape| {
        run(ids, on_properties(move |properties| edit::set_geometry(properties, Geometry::preset(shape).write())))
    };
    let ids = if changes { Some(selected(editor)?.0) } else { None };
    if let Some(ids) = ids.clone() {
        let (weak, own) = (editor.to_ref().downgrade(), shapes.downgrade());
        let show = move |index: Option<usize>| {
            let (Some(editor), Some(shapes)) = (weak.upgrade(), own.upgrade()) else { return };
            let shape = index.and_then(|index| shapes.shape_at(index));
            editor.preview_with(shape.map(|shape| Rc::new(set(&ids, shape)) as Rc<crate::editor::Preview>));
        };
        shapes.gallery().previewed(show).detach();
    }
    let (weak, close) = (editor.to_ref().downgrade(), Rc::clone(done));
    shapes
        .picked(move |shape| {
            let Some(editor) = weak.upgrade() else { return };
            close();
            editor.preview_with(None);
            editor.focus_cells();
            match &ids {
                Some(ids) => editor.edit("Change Shape", false, set(ids, shape)),
                None => editor.draw_shape(shape.name()),
            };
        })
        .detach();
    let scroll = ScrollViewer::new();
    scroll.set_max_height(460.0);
    // The bar for scrolling is beside the shapes.
    shapes.set_margin(ferroui_base::Thickness::new(0.0, 0.0, 12.0, 0.0));
    scroll.set_content(Some(Rc::new(shapes)));
    let stack = StackPanel::new();
    stack.children().add(scroll);
    if !changes {
        let line = |text: &str, icon: &'static str, form: &'static str| {
            Row::other(text, icon, move |editor: &SpreadsheetEditor| editor.draw_shape(form))
        };
        let rows = vec![
            line("Line", "Line", "line"),
            line("Arrow", "Arrow", "straightConnector1"),
            line("Elbow Connector", "ElbowConnector", "bentConnector3"),
            line("Curved Connector", "CurvedConnector", "curvedConnector3"),
            Row::Command(crate::commands::EditorCommand::InsertTextBox),
        ];
        add_rows(&stack, rows, editor, done);
    }
    Some(stack.upcast())
}

/// A shape of a gallery, with a text of a size.
fn sample_shape(text: &str) -> DrawingObject {
    DrawingObject::of_shape("roundRect", text)
}

/// Tiles of a shape that is changed in several ways.
fn shape_tiles(
    samples: &Rc<DrawingSamples>,
    sample: &DrawingObject,
    scale: f64,
    margin: f64,
    changes: impl Iterator<Item = Change>,
) -> Vec<DrawTile> {
    let tile = |(index, change): (usize, Change)| {
        let object = sample.with_changes(|element| each_shape(element, &*change));
        samples.tile(drawing_of(object, index as u32 + 1), scale, margin, true)
    };
    changes.enumerate().map(tile).collect()
}

/// Gives a shape the style of a gallery, and takes away what it had by itself.
fn set_style(style: ShapeStyle, line: ShapeStyle) -> Change {
    Rc::new(move |element: &mut Element| {
        let style = if element.local == "cxnSp" { &line } else { &style };
        if let Some(properties) = element.child_mut(Ns::XDR, "spPr") {
            edit::set_fill(properties, None);
            edit::set_line(properties, None);
            edit::set_effects(properties, None);
        }
        if element.local != "pic" {
            const ORDER: [&str; 5] = ["nvSpPr", "nvCxnSpPr", "spPr", "style", "txBody"];
            set_child(element, &ORDER, &["style"], Some(style.write(Ns::XDR)));
        }
    })
}

pub(super) fn style_gallery(editor: &SpreadsheetEditor) -> Option<Gallery> {
    let (ids, first) = selected(editor)?;
    let (_, now, is_line) = look_of(first.as_ref());
    let samples = DrawingSamples::new(&*editor.session()?);
    let count = if is_line { 3 } else { StyleEffect::ALL.len() };
    let mut styles = Vec::new();
    for index in 0..count {
        for color in ShapeStyle::COLORS {
            let (weight, effect) = (index.min(2) as u32 + 1, StyleEffect::ALL[index]);
            let (line, shape) = (ShapeStyle::of_line(weight, color), ShapeStyle::of_gallery(effect, color));
            let color = PaletteColor::Theme(color, 0).name();
            let name = if is_line { format!("Line {weight}: {color}") } else { format!("{}: {color}", effect.name()) };
            styles.push((name, if is_line { line.clone() } else { shape }, line));
        }
    }
    let sample = if is_line { DrawingObject::connector("line", (false, false)) } else { sample_shape("Abc") };
    let changes = styles.iter().map(|(_, style, line)| set_style(style.clone(), line.clone()));
    let tiles = shape_tiles(&samples, &sample, 1.0, 7.0, changes);
    let selected = styles.iter().position(|(_, style, _)| now.as_ref() == Some(style));
    let choices = styles.into_iter().zip(tiles).map(|((name, style, line), draw)| {
        // A line in a group of shapes gets the style for lines.
        let style = if is_line { ShapeStyle::of_gallery(StyleEffect::ColoredFill, ShapeStyle::COLORS[1]) } else { style };
        Choice::new(name, draw, run(&ids, set_style(style, line)))
    });
    Some(Gallery::new("Shape Style", (70.0, 46.0), 7).part("Theme Styles", choices.collect()).selected(selected))
}

fn set_bevel(bevel: Option<Bevel>) -> Change {
    on_look(move |look| {
        let mut shape = look.shape.as_deref().cloned().unwrap_or_default();
        shape.top_bevel = bevel;
        look.shape = Some(Arc::new(shape));
        look.scene.get_or_insert_default();
    })
}

fn set_camera(camera: &'static str) -> Change {
    on_look(move |look| {
        let mut scene = look.scene.as_deref().cloned().unwrap_or_default();
        (scene.camera, scene.rotation, scene.field_of_view) = (camera.into(), None, None);
        look.scene = Some(Arc::new(scene));
    })
}

pub(super) fn effect_gallery(editor: &SpreadsheetEditor) -> Option<Gallery> {
    let (ids, _) = selected(editor)?;
    let objects = editor.objects()?;
    let (scope, is_chart) = (objects.scope(), objects.has_chart());
    let samples = DrawingSamples::new(&*editor.session()?);
    let sample = sample_shape("");
    let mut gallery = Gallery::new("Shape Effects", (52.0, 44.0), 7);
    let tiles = |changes: &[(String, Change)]| {
        shape_tiles(&samples, &sample, 1.5, 13.0, changes.iter().map(|(_, change)| Rc::clone(change)))
    };
    let groups = [
        ("Shadow", EffectGroup::Shadow),
        ("Reflection", EffectGroup::Reflection),
        ("Glow", EffectGroup::Glow),
        ("Soft Edges", EffectGroup::SoftEdges),
    ];
    for (title, group) in groups {
        let presets = EffectPreset::all(group);
        let change = |preset: &EffectPreset| {
            let (name, preset) = (preset.name.clone(), preset.clone());
            let change = on_look(move |look| {
                let mut effects = look.effects.as_deref().cloned().unwrap_or_else(Effects::default);
                preset.apply(&mut effects);
                look.effects = Some(Arc::new(effects));
            });
            (name, change)
        };
        let tiles = tiles(&presets.iter().map(change).collect::<Vec<_>>());
        let choices = presets.into_iter().zip(tiles).map(|(preset, draw)| {
            let name = preset.name.clone();
            Choice::new(name, draw, scope.change(move |objects| objects.change_effects(&|effects| preset.apply(effects))))
        });
        gallery = gallery.part(title, choices.collect());
    }
    // The depth of a chart is that of its data.
    if is_chart {
        return Some(gallery);
    }
    let part = |gallery: Gallery, title: &str, changes: Vec<(String, Change)>| {
        let tiles = tiles(&changes);
        let choices = changes.into_iter().zip(tiles).map(|((name, change), draw)| Choice::new(name, draw, run(&ids, change)));
        gallery.part(title, choices.collect())
    };
    let bevels = bevel_presets().into_iter().map(|(name, bevel)| (name.to_owned(), set_bevel(Some(bevel))));
    let gallery = part(gallery, "Bevel", std::iter::once(("No Bevel".to_owned(), set_bevel(None))).chain(bevels).collect());
    let gallery =
        part(gallery, "3-D Rotation", CAMERAS.iter().map(|(camera, name)| ((*name).to_owned(), set_camera(camera))).collect());
    Some(gallery)
}

/// The color of a fill for a palette.
fn color_of(fill: Option<&Fill>) -> Option<PaletteColor> {
    match fill? {
        Fill::None => Some(PaletteColor::None),
        Fill::Solid(color) => PaletteColor::from_drawing(color),
        _ => None,
    }
}

/// A change of the look of what is selected.
type Look = Box<dyn Fn(&mut Objects)>;

fn set_fill(color: PaletteColor) -> Look {
    let fill = color.to_drawing().map_or(Fill::None, Fill::Solid);
    Box::new(move |objects| objects.fill(&fill))
}

fn set_outline(color: PaletteColor) -> Look {
    let fill = color.to_drawing().map_or(Fill::None, Fill::Solid);
    Box::new(move |objects| objects.outline(&|line| line.fill = Some(fill.clone())))
}

/// Does what a color of the palettes for shapes does.
pub(super) fn apply_color(editor: &SpreadsheetEditor, flyout: EditorFlyout, color: PaletteColor) -> bool {
    let change = match flyout {
        EditorFlyout::ShapeFill => set_fill(color),
        _ => set_outline(color),
    };
    editor.change_objects(change)
}

fn shape_palette(
    editor: &SpreadsheetEditor,
    flyout: EditorFlyout,
    now: Option<PaletteColor>,
    scope: ObjectScope,
    done: &Rc<dyn Fn()>,
) -> Ref<Control> {
    let (none, set): (_, fn(PaletteColor) -> Look) = match flyout {
        EditorFlyout::ShapeFill => ("No Fill", set_fill),
        _ => ("No Outline", set_outline),
    };
    let show =
        move |color, workbook: &mut Workbook, sheet, ranges: &[RangeRef]| scope.change(set(color))(workbook, sheet, ranges);
    let pick = move |editor: &SpreadsheetEditor, color| {
        editor.remember_choice(flyout, color);
        apply_color(editor, flyout, color);
    };
    palette(editor, Some(none), now, done, show, pick).upcast()
}

pub(super) fn fill_palette(editor: &SpreadsheetEditor, done: &Rc<dyn Fn()>) -> Option<Ref<Control>> {
    let objects = editor.objects()?;
    let now = color_of(objects.look().and_then(|look| look.fill.as_ref()).map(|fill| &fill.value));
    Some(shape_palette(editor, EditorFlyout::ShapeFill, now, objects.scope(), done))
}

const INK: u32 = 0xFF30_3030;

/// A white tile with a line.
fn line_tile(line: impl Fn(&mut DrawingContext, Rect, f64) + 'static) -> DrawTile {
    Rc::new(move |context: &mut DrawingContext, area: Rect| {
        context.draw_rectangle(Some(&brush(0xFFFF_FFFF)), None, area.inflate(-1.0), 2.0, 2.0, &Default::default());
        line(context, area, area.y + area.height / 2.0);
    })
}

const WEIGHTS: [f64; 9] = [0.25, 0.5, 0.75, 1.0, 1.5, 2.25, 3.0, 4.5, 6.0];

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

/// Draws an end of a line; `toward` is the way to its other end.
fn draw_end(context: &mut DrawingContext, kind: ArrowKind, x: f64, y: f64, toward: f64) {
    match kind {
        ArrowKind::None => {}
        ArrowKind::Oval => {
            let dot = Rect::new(x - 3.0, y - 3.0, 6.0, 6.0);
            context.draw_rectangle(Some(&brush(INK)), None, dot, 3.0, 3.0, &Default::default());
        }
        _ => {
            for side in [-4.0, 4.0] {
                context.draw_line(&pen(INK, 1.5), Point::new(x, y), Point::new(x + toward * 6.0, y + side));
            }
        }
    }
}

pub(super) fn outline_flyout(editor: &SpreadsheetEditor, done: &Rc<dyn Fn()>) -> Option<Ref<Control>> {
    let objects = editor.objects()?;
    let (scope, is_line) = (objects.scope(), objects.is_line());
    let now = color_of(objects.look().and_then(|look| look.line.as_ref()).and_then(|line| line.value.fill.as_ref()));
    let stack = StackPanel::new();
    stack.set_spacing(4.0);
    stack.children().add(shape_palette(editor, EditorFlyout::ShapeOutline, now, scope.clone(), done));
    let weights = WEIGHTS.map(|points| {
        let draw = line_tile(move |context, area, y| {
            let pen = pen(INK, points * 96.0 / 72.0);
            context.draw_line(&pen, Point::new(area.x + 5.0, y), Point::new(area.right() - 5.0, y));
        });
        let change = scope.change(move |objects| {
            objects.outline(&|line| {
                line.width = Some((points * EMU_PER_POINT as f64) as i64);
                if line.fill.as_ref().is_none_or(|fill| *fill == Fill::None) {
                    line.fill = Some(Fill::Solid(DrawingColor::scheme(SchemeColor::Slot(SchemeSlot::Accent1))));
                }
            });
        });
        Choice::new(format!("{points} pt"), draw, change)
    });
    let dashes = DASHES.map(|(name, kind)| {
        let draw = line_tile(move |context, area, y| {
            let pattern = kind.pattern();
            let end = area.right() - 5.0;
            let (mut x, mut index) = (area.x + 5.0, 0);
            while x < end {
                let length = pattern.get(index % pattern.len().max(1)).map_or(area.width, |length| length * 2.0);
                if index % 2 == 0 {
                    context.draw_line(&pen(INK, 2.0), Point::new(x, y), Point::new((x + length).min(end), y));
                }
                (x, index) = (x + length, index + 1);
            }
        });
        let change = scope.change(move |objects| objects.outline(&|line| line.dash = Some(LineDash::Preset(kind))));
        Choice::new(name, draw, change)
    });
    let mut gallery = Gallery::new("Shape Outline", (38.0, 24.0), 5).part("Weight", weights.into()).part("Dashes", dashes.into());
    if is_line {
        let arrows = ENDS.map(|(name, head, tail)| {
            let draw = line_tile(move |context, area, y| {
                let (left, right) = (area.x + 6.0, area.right() - 6.0);
                context.draw_line(&pen(INK, 1.5), Point::new(left, y), Point::new(right, y));
                draw_end(context, head, left, y, 1.0);
                draw_end(context, tail, right, y, -1.0);
            });
            let change = scope.change(move |objects| {
                objects.outline(&|line| (line.head, line.tail) = (Some(LineEnd::new(head)), Some(LineEnd::new(tail))));
            });
            Choice::new(name, draw, change)
        });
        gallery = gallery.part("Arrows", arrows.into());
    }
    gallery.spacing = 2.0;
    stack.children().add(gallery.control(editor, done));
    Some(stack.upcast())
}

// Pictures

/// Tiles of the selected picture, each changed in another way. They show a small copy of it, so that
/// effects are quick to draw.
fn picture_gallery(
    editor: &SpreadsheetEditor,
    step: &'static str,
    (tile, scale, margin): ((f64, f64), f64, f64),
    columns: i32,
    parts: Vec<(&str, Vec<(String, Change)>)>,
) -> Option<Gallery> {
    let (ids, first) = selected(editor)?;
    let object = first.as_ref().and_then(markup_of).filter(|object| object.content().local == "pic")?;
    let samples = DrawingSamples::new(&*editor.session()?);
    let aspect = editor.grid().size_of(first?.id).map_or(1.0, |size| size.width / size.height.max(1.0));
    let small = samples.small_copy(&object, aspect);
    let mut gallery = Gallery::new(step, tile, columns);
    let mut number = 0;
    for (title, changes) in parts {
        let choice = |(name, change): (String, Change)| {
            number += 1;
            let sample = drawing_of(small.with_changes(|element| each_shape(element, &*change)), number);
            Choice::new(name, samples.picture(sample, aspect, scale, margin), run(&ids, change))
        };
        gallery = gallery.part(title, changes.into_iter().map(choice).collect());
    }
    Some(gallery)
}

pub(super) fn picture_style_gallery(editor: &SpreadsheetEditor) -> Option<Gallery> {
    let looks = PictureLook::all().iter().map(|look| (look.name.to_owned(), on_look(move |properties| look.apply(properties))));
    picture_gallery(editor, "Picture Style", ((82.0, 66.0), 2.8, 11.0), 6, vec![("", looks.collect())])
}

/// Changes the effects of the image of a picture: those of a kind make place for another one.
fn with_effect(is_kind: fn(&PictureEffect) -> bool, effect: Option<PictureEffect>) -> Change {
    Rc::new(move |element: &mut Element| {
        let Some(old) = element.child_mut(Ns::XDR, "blipFill") else { return };
        let mut fill = PictureFill::read(old);
        fill.blip.effects.retain(|effect| !is_kind(effect));
        fill.blip.effects.extend(effect.clone());
        if let Some(blip) = old.child_mut(Ns::A, "blip") {
            *blip = fill.blip.write();
        }
    })
}

pub(super) fn correction_gallery(editor: &SpreadsheetEditor) -> Option<Gallery> {
    let mut changes = Vec::new();
    for contrast in [-40, -20, 0, 20, 40] {
        for brightness in [-40, -20, 0, 20, 40] {
            let name = format!("Brightness: {brightness:+}% Contrast: {contrast:+}%").replace("+0%", "0%");
            let effect = PictureEffect::Luminance { brightness: brightness * 1_000, contrast: contrast * 1_000 };
            let effect = ((brightness, contrast) != (0, 0)).then_some(effect);
            changes.push((name, with_effect(|effect| matches!(effect, PictureEffect::Luminance { .. }), effect)));
        }
    }
    picture_gallery(editor, "Picture Corrections", ((72.0, 54.0), 1.6, 3.0), 5, vec![("Brightness/Contrast", changes)])
}

pub(super) fn recolor_gallery(editor: &SpreadsheetEditor) -> Option<Gallery> {
    use ferroui_drawingml::color::TransformKind::{Shade, Tint};
    use PictureEffect as E;
    fn is_recolored(effect: &E) -> bool {
        matches!(effect, E::Grayscale | E::BlackAndWhite(_) | E::Duotone(..) | E::ColorReplace(_))
    }
    let saturation = [0, 33, 66, 100, 200, 300, 400].map(|percent: i32| {
        let effect = E::Hsl { hue: 0, saturation: (percent - 100) * 1_000, luminance: 0 };
        let change = with_effect(|effect| matches!(effect, E::Hsl { .. }), (percent != 100).then_some(effect));
        (format!("Saturation: {percent}%"), change)
    });
    let recolor = |name: &str, effect: Option<E>| (name.to_owned(), with_effect(is_recolored, effect));
    let (black, white) = (DrawingColor::rgb(0), DrawingColor::rgb(0xFF_FFFF));
    let mut colors = vec![
        recolor("No Recolor", None),
        recolor("Grayscale", Some(E::Grayscale)),
        recolor("Sepia", Some(E::Duotone(DrawingColor::rgb(0x2B_1D0E), DrawingColor::rgb(0xF6_E7C8)))),
        recolor("Washout", Some(E::Duotone(DrawingColor::rgb(0x9A_9A9A), white.clone()))),
        recolor("Black and White: 25%", Some(E::BlackAndWhite(25_000))),
        recolor("Black and White: 50%", Some(E::BlackAndWhite(50_000))),
        recolor("Black and White: 75%", Some(E::BlackAndWhite(75_000))),
    ];
    let accents = &ShapeStyle::COLORS[1..];
    for (number, color) in accents.iter().enumerate() {
        let light = DrawingColor::scheme(*color).with(Tint, 45_000);
        colors.push(recolor(&format!("Accent {}, Dark", number + 1), Some(E::Duotone(black.clone(), light))));
    }
    for (number, color) in accents.iter().enumerate() {
        let dark = DrawingColor::scheme(*color).with(Shade, 45_000);
        colors.push(recolor(&format!("Accent {}, Light", number + 1), Some(E::Duotone(dark, white.clone()))));
    }
    let parts = vec![("Color Saturation", saturation.into()), ("Recolor", colors)];
    picture_gallery(editor, "Picture Color", ((72.0, 54.0), 1.6, 3.0), 7, parts)
}

pub(super) fn transparency_gallery(editor: &SpreadsheetEditor) -> Option<Gallery> {
    let changes = [0, 15, 30, 50, 65, 80, 95].map(|percent: i32| {
        let effect = (percent > 0).then_some(PictureEffect::Opacity((100 - percent) * 1_000));
        let change = with_effect(|effect| matches!(effect, PictureEffect::Opacity(_)), effect);
        (format!("Transparency: {percent}%"), change)
    });
    picture_gallery(editor, "Picture Transparency", ((72.0, 54.0), 1.6, 3.0), 7, vec![("", changes.into())])
}

/// Takes away what was done to a picture.
pub(super) fn reset_pictures(editor: &SpreadsheetEditor) -> bool {
    let Some((ids, _)) = selected(editor) else { return false };
    let change: Change = Rc::new(|element: &mut Element| {
        if element.local != "pic" {
            return;
        }
        if let Some(blip) = element.child_mut(Ns::XDR, "blipFill").and_then(|fill| fill.child_mut(Ns::A, "blip")) {
            let mut own = Blip::read(blip);
            own.effects.clear();
            *blip = own.write();
        }
        if let Some(properties) = element.child_mut(Ns::XDR, "spPr") {
            edit::set_geometry(properties, Geometry::rectangle().write());
            edit::set_fill(properties, None);
            edit::set_line(properties, None);
            edit::set_effects(properties, None);
            edit::set_three_d(properties, None, None);
        }
    });
    editor.edit("Reset Picture", false, run(&ids, change))
}

// Charts

/// The size of the pictures of kinds, and of those of the chart itself.
const KIND: (f64, f64) = (66.0, 50.0);
const LARGE: (f64, f64) = (116.0, 84.0);

/// The kinds of some families as pictures of them.
fn kinds(
    editor: &SpreadsheetEditor,
    families: &[ChartFamily],
    step: &'static str,
    is_of_pivot: bool,
    choice: impl Fn(ferroui_controls_office::Tile, ChartKind) -> Choice,
) -> Option<(Gallery, Vec<ChartKind>)> {
    let samples = DrawingSamples::new(&*editor.session()?);
    let (mut gallery, mut all) = (Gallery::new(step, KIND, if families.is_empty() { 7 } else { 4 }), Vec::new());
    let mut known: Vec<_> = chart_families().into_iter().chain(extended_chart_families()).collect();
    if !families.is_empty() {
        known.retain(|known| families.contains(&known.family));
        known.sort_by_key(|known| families.iter().position(|family| *family == known.family));
    }
    for family in known {
        let tile = |kind: ChartKind| choice(samples.chart(kind.name(), 3.0, move || sample_chart(kind, false)), kind);
        let kinds = family.kinds.iter().copied().filter(|kind| !is_of_pivot || can_show_table(*kind));
        let before = all.len();
        all.extend(kinds);
        if all.len() > before {
            gallery = gallery.part(family.name, all[before..].iter().copied().map(tile).collect());
        }
    }
    Some((gallery, all))
}

/// Charts to insert for the selected cells: those of some families, or all of them.
pub(super) fn insert_gallery(editor: &SpreadsheetEditor, families: &[ChartFamily]) -> Option<Gallery> {
    let insert =
        |tile: ferroui_controls_office::Tile, kind| Choice::act(tile.name, tile.draw, move |editor| editor.insert_chart(kind));
    let (gallery, _) = kinds(editor, families, "Insert Chart", false, insert)?;
    Some(gallery.row("More Charts…", "Chart", |editor| editor.show_insert_chart()))
}

/// The selected chart.
fn selected_chart(editor: &SpreadsheetEditor) -> Option<Drawing> {
    let [id] = editor.grid().selected_drawings()[..] else { return None };
    let found = editor.session()?.read_sheet(|_, sheet| sheet.drawings.iter().find(|drawing| drawing.id == id).cloned())?;
    found.filter(crate::charts::is_chart)
}

/// A change of a chart as a gallery makes it.
fn on_chart(
    id: u32,
    change: impl Fn(&mut ChartEditor<'_>) + 'static,
) -> impl Fn(&mut Workbook, SheetId, &[RangeRef]) -> Result + 'static {
    move |workbook: &mut Workbook, sheet, _: &[RangeRef]| {
        workbook.change_drawings(sheet, &[id], |drawing| {
            let changed = object_of(drawing).and_then(|object| with_chart_changed(object, &change));
            if let Some(object) = changed {
                drawing.content = DrawingContent::Other(Arc::new(object));
            }
        })
    }
}

pub(super) fn kind_gallery(editor: &SpreadsheetEditor) -> Option<Gallery> {
    let chart = selected_chart(editor)?;
    let id = chart.id;
    let is_of_pivot = object_of(&chart)?.chart()?.markup().is_some_and(|space| names_of(space).is_some());
    let set = |tile: ferroui_controls_office::Tile, kind| {
        Choice::new(
            tile.name,
            tile.draw,
            on_chart(id, move |chart| {
                chart.set_kind(kind);
            }),
        )
    };
    let (gallery, all) = kinds(editor, &[], "Chart Type", is_of_pivot, set)?;
    let now = kind_of(&chart);
    Some(gallery.selected(all.iter().position(|kind| Some(*kind) == now)))
}

fn with_choice(space: &Rc<ChartSpace>, choice: &ChartChoice) -> impl Fn(&mut ChartEditor<'_>) + 'static {
    let (space, choice) = (Rc::clone(space), choice.clone());
    move |chart: &mut ChartEditor<'_>| {
        choice.apply(&space, chart);
    }
}

/// The selected chart with each of some choices made.
fn chart_pictures(
    editor: &SpreadsheetEditor,
    step: &'static str,
    choices: fn(&ChartSpace) -> Vec<ChartChoice>,
) -> Option<Gallery> {
    let drawing = selected_chart(editor)?;
    let space = Rc::new(chart_of(&drawing)?);
    let samples = DrawingSamples::new(&*editor.session()?);
    // The texts are as large as on the worksheet, in a chart with the form of the tile.
    let width = editor.grid().size_of(drawing.id).map_or(480.0, |size| size.width);
    let scale = (width / LARGE.0).clamp(3.0, 6.0);
    let object = Rc::new(object_of(&drawing)?.clone());
    let choices = choices(&space).into_iter().map(|choice| {
        let (own, change) = (Rc::clone(&object), with_choice(&space, &choice));
        let tile = samples.chart(&choice.name, scale, move || {
            let changed = with_chart_changed(&own, &change)?;
            ChartSpace::read(changed.chart()?.markup()?, Defaults::Later).ok()
        });
        let draw = tile.draw;
        // A chart without a ground is seen on that of the cells.
        let on_paper: DrawTile = Rc::new(move |context: &mut DrawingContext, area: Rect| {
            context.draw_rectangle(Some(&brush(0xFFFF_FFFF)), None, area.inflate(-1.0), 2.0, 2.0, &Default::default());
            draw(context, area);
        });
        Choice::new(tile.name, on_paper, on_chart(drawing.id, with_choice(&space, &choice)))
    });
    let choices: Vec<Choice> = choices.collect();
    (!choices.is_empty()).then(|| Gallery::new(step, LARGE, 4).part("", choices))
}

pub(super) fn layout_gallery(editor: &SpreadsheetEditor) -> Option<Gallery> {
    chart_pictures(editor, "Chart Layout", chart_layouts)
}

pub(super) fn chart_style_gallery(editor: &SpreadsheetEditor) -> Option<Gallery> {
    chart_pictures(editor, "Chart Style", chart_styles)
}

pub(super) fn chart_color_gallery(editor: &SpreadsheetEditor) -> Option<Gallery> {
    let drawing = selected_chart(editor)?;
    let space = Rc::new(chart_of(&drawing)?);
    let session = editor.session()?;
    let theme = session.read_workbook(|workbook| ferroui_spreadsheet_xlsx::theme_of(session.source().theme(), workbook));
    let map = ferroui_drawingml::color::ColorMap::default();
    let context = ferroui_drawingml::properties::ThemeContext { theme: &theme, map: &map };
    let all = chart_colors(&space);
    let selected = all.iter().position(|(_, choice)| choice.is_on);
    let mut groups = [Vec::new(), Vec::new()];
    for (colors, choice) in all {
        let tile = colors_tile(choice.name.clone(), colors, &|color| context.resolve(color));
        let is_one = matches!(colors, ChartColors::Shades(_));
        groups[usize::from(is_one)].push(Choice::new(tile.name, tile.draw, on_chart(drawing.id, with_choice(&space, &choice))));
    }
    let [several, one] = groups;
    let gallery = Gallery::new("Chart Colors", (150.0, 26.0), 1).part("Colorful", several).part("Monochromatic", one);
    Some(gallery.selected(selected))
}

/// A menu for each element that the selected chart can have.
pub(super) fn chart_element_menu(editor: &SpreadsheetEditor) -> Vec<Entry> {
    let Some(space) = selected_chart(editor).and_then(|drawing| chart_of(&drawing)) else { return Vec::new() };
    let space = Rc::new(space);
    let menu = |element: ferroui_controls_office::ChartElement| {
        let mut entries = Vec::new();
        for choice in element.choices {
            if choice.begins_group {
                entries.push(Entry::Line);
            }
            let (name, change) = (element.name, with_choice(&space, &choice));
            let run = move |editor: &SpreadsheetEditor| editor.change_chart(name, &change);
            entries.push(Entry::other(choice.name, choice.is_on, run));
        }
        Entry::Menu(element.name, entries)
    };
    chart_elements(&space, editor.grid().chart_part()).into_iter().map(menu).collect()
}

/// The parts of the selected chart, to select one that is hard to hit.
pub(super) fn chart_part_menu(editor: &SpreadsheetEditor) -> Vec<Entry> {
    let grid = editor.grid();
    let chart = match grid.selected_drawings()[..] {
        [id] => grid.painted_chart(id),
        _ => None,
    };
    let Some(chart) = chart else { return Vec::new() };
    let now = grid.chart_part().unwrap_or(Part::ChartArea);
    let entry = |part: Part| {
        let run = move |editor: &SpreadsheetEditor| editor.grid().select_chart_part(Some(part));
        Entry::other(chart_part_name(&chart.space, part), part == now, run)
    };
    grid.chart_parts().into_iter().map(entry).collect()
}
