//! Galleries for pictures and shapes.

use super::gallery::{add_rows, palette, Choice, Gallery, Row, Run};
use super::sample::{sketch, text_lines, Frame, Samples};
use super::text::PALE;
use super::WordFlyout;
use crate::canvas::{brush, pen, WordTool};
use crate::commands::WordCommand as C;
use crate::session::WordSession;
use crate::word_editor::WordEditor;
use ferroui_base::layout::HorizontalAlignment;
use ferroui_base::media::DrawingContext;
use ferroui_base::{Point, Rect, Ref};
use ferroui_controls::{Control, ScrollViewer, StackPanel};
use ferroui_controls_office::{DrawTile, PaletteColor, ShapeGallery};
use ferroui_drawingml::color::{DrawingColor, SchemeColor, SchemeSlot, TransformKind};
use ferroui_drawingml::effect::Effects;
use ferroui_drawingml::fill::{Fill, FILLS};
use ferroui_drawingml::geometry::{PresetShape, ShapeCategory};
use ferroui_drawingml::line::{ArrowKind, DashKind, Line, LineDash, LineEnd};
use ferroui_drawingml::looks::{bevel_presets, EffectGroup, EffectPreset, PictureLook, CAMERAS};
use ferroui_drawingml::picture::{Blip, PictureEffect};
use ferroui_drawingml::properties::{Geometry, ShapeProperties, ShapeStyle, StyleEffect};
use ferroui_drawingml::three_d::{Bevel, Scene3D, Shape3D};
use ferroui_drawingml::xml::Named as _;
use ferroui_openxml::units::{pixels_to_emu, EMU_PER_POINT};
use ferroui_openxml::Ns;
use ferroui_word_model::edit::{Action, Editor, ShapeLook};
use ferroui_word_model::{
    Anchor, AnchorAlign, Drawing, HorizontalBase, Justification, ParagraphProps, Place, Position,
    RunProps, StoryId, TextWrap, VerticalBase, WrapSide,
};
use std::rc::Rc;

/// The selected picture or shape.
fn selected(session: &WordSession) -> Option<(Position, Drawing)> {
    session.read(|editor| {
        let at = editor.selected_object()?;
        let drawing = editor.document().drawing_at(&at)?.clone();
        Some((at, drawing))
    })
}

fn change(editor: &mut Editor, change: impl FnOnce(&mut Drawing)) {
    if let Some(at) = editor.selected_object() {
        editor.change_drawing(&at, change);
    }
}

// ----- Where an object is -----

pub(super) fn position_gallery(session: &Rc<WordSession>) -> Option<Gallery> {
    let (_, drawing) = selected(session)?;
    let now = drawing.anchor.as_deref().map(|anchor| {
        let align = |place: Place| match place {
            Place::Align(align) => Some(align),
            _ => None,
        };
        (align(anchor.horizontal.1), align(anchor.vertical.1))
    });
    let inline = {
        let mut parts = text_lines(Rect::new(0.14, 0.12, 0.72, 0.76), 9, PALE);
        parts.retain(|(line, _)| line.y < 0.28 || line.y > 0.5);
        parts.push((Rect::new(0.14, 0.29, 0.3, 0.2), BLUE));
        Choice::new("In Line with Text", sketch(0.773, parts), |editor| {
            if let Some(at) = editor.selected_object() {
                editor.set_object_wrap(&at, None);
            }
        })
    };
    let (mut choices, mut chosen) = (Vec::new(), None);
    for (row, (vertical, high)) in [
        (AnchorAlign::Top, "Top"),
        (AnchorAlign::Center, "Middle"),
        (AnchorAlign::Bottom, "Bottom"),
    ]
    .into_iter()
    .enumerate()
    {
        for (column, (horizontal, side)) in [
            (AnchorAlign::Left, "Left"),
            (AnchorAlign::Center, "Center"),
            (AnchorAlign::Right, "Right"),
        ]
        .into_iter()
        .enumerate()
        {
            if now == Some((Some(horizontal), Some(vertical))) {
                chosen = Some(choices.len() + 1);
            }
            let place = Rect::new(
                0.14 + 0.21 * column as f64,
                0.12 + 0.28 * row as f64,
                0.3,
                0.2,
            );
            let mut parts = Vec::new();
            for (line, color) in text_lines(Rect::new(0.14, 0.12, 0.72, 0.76), 9, PALE) {
                if line.bottom() < place.y || line.y > place.bottom() {
                    parts.push((line, color));
                    continue;
                }
                let (left, right) = (place.x - 0.04, place.right() + 0.04);
                if left > line.x + 0.02 {
                    parts.push((Rect::new(line.x, line.y, left - line.x, line.height), color));
                }
                if right < line.right() - 0.02 {
                    let width = line.right() - right;
                    parts.push((Rect::new(right, line.y, width, line.height), color));
                }
            }
            parts.push((place, BLUE));
            let name = format!("{high} {side} with Square Text Wrapping");
            choices.push(Choice::new(name, sketch(0.773, parts), move |editor| {
                change(editor, |drawing| {
                    let old = drawing.anchor.as_deref().cloned().unwrap_or_default();
                    drawing.set_anchor(Some(&Anchor {
                        horizontal: (HorizontalBase::Margin, Place::Align(horizontal)),
                        vertical: (VerticalBase::Margin, Place::Align(vertical)),
                        wrap: TextWrap::Square(WrapSide::Both),
                        behind_text: false,
                        ..old
                    }));
                });
            }));
        }
    }
    let selected = if drawing.anchor.is_none() {
        Some(0)
    } else {
        chosen
    };
    Some(
        Gallery::new((50.0, 62.0), 3)
            .part("In Line with Text", vec![inline])
            .part("With Text Wrapping", choices)
            .selected(selected)
            .rows(&[C::ObjectDialog]),
    )
}

const BLUE: u32 = 0xFF3A_78C2;

// ----- What a shape looks like -----

/// A sheet with one shape that has a short text, changed by a choice and by what it shows.
fn shape_tile(
    samples: &Samples,
    size: (f64, f64),
    margin: f64,
    text: &'static str,
    run: Run,
) -> DrawTile {
    let (width, height) = (size.0 - 2.0 * margin, size.1 - 2.0 * margin);
    samples.tile(Frame::of(size.0, size.1).margins(0.0, 0.0), move |editor| {
        let anchor = Anchor {
            horizontal: (HorizontalBase::Page, Place::Offset(pixels_to_emu(margin))),
            vertical: (VerticalBase::Page, Place::Offset(pixels_to_emu(margin))),
            wrap: TextWrap::None,
            ..Anchor::default()
        };
        let look = ShapeLook::accent();
        let size = (pixels_to_emu(width), pixels_to_emu(height));
        let Some(story) = editor.insert_box(("roundRect", "Shape"), size, &anchor, &look) else {
            return;
        };
        if !text.is_empty() {
            editor.insert_text(text);
            super::text::select_story(editor);
            let mut small = RunProps::default();
            small.set_size(20);
            editor.format_text(&small);
            editor.format_paragraphs(&ParagraphProps {
                justification: Some(Justification::Center),
                before: Some(0),
                after: Some(0),
                ..ParagraphProps::default()
            });
        }
        select_shape(editor, story);
        run(editor);
    })
}

/// Selects the shape that a text is in.
fn select_shape(editor: &mut Editor, story: StoryId) {
    if let Some(at) = editor.document().drawing_of(story) {
        let end = at.with_offset(at.offset as usize + 1);
        editor.select(ferroui_word_model::edit::Selection::new(at, end));
    }
}

/// The style of the selected shape.
fn style_of(drawing: &Drawing) -> Option<ShapeStyle> {
    drawing.part("style").map(ShapeStyle::read)
}

pub(super) fn style_gallery(session: &Rc<WordSession>) -> Option<Gallery> {
    let (_, drawing) = selected(session)?;
    drawing.part("spPr")?;
    let (samples, size) = (Samples::new(session), (66.0, 44.0));
    let is_line = drawing.is_line();
    let now = style_of(&drawing);
    let (mut choices, mut chosen) = (Vec::new(), None);
    let count = if is_line { 3 } else { StyleEffect::ALL.len() };
    for index in 0..count {
        for color in ShapeStyle::COLORS {
            let shown = PaletteColor::Theme(color, 0).name();
            let (name, style) = if is_line {
                let weight = index as u32 + 1;
                (
                    format!("Line {weight}: {shown}"),
                    ShapeStyle::of_line(weight, color),
                )
            } else {
                let effect = StyleEffect::ALL[index];
                (
                    format!("{}: {shown}", effect.name()),
                    ShapeStyle::of_gallery(effect, color),
                )
            };
            if now.as_ref() == Some(&style) {
                chosen = Some(choices.len());
            }
            let element = style.write(Ns::WPS);
            let run: Run = Rc::new(move |editor: &mut Editor| {
                change(editor, |drawing| {
                    drawing.set_style(element.clone());
                    // What the shape has of its own would hide the style.
                    drawing.set_look(&FILLS, None);
                    drawing.set_look(&Effects::ELEMENTS, None);
                    if drawing.is_line() {
                        let line = line_of(drawing);
                        let ends = Line {
                            head: line.head,
                            tail: line.tail,
                            ..Line::default()
                        };
                        drawing.set_look(&["ln"], Some(ends.write("ln")));
                    } else {
                        drawing.set_look(&["ln"], None);
                    }
                });
            });
            let draw = if is_line {
                line_sample(&samples, size, Rc::clone(&run))
            } else {
                shape_tile(&samples, size, 6.0, "Abc", Rc::clone(&run))
            };
            choices.push(Choice { name, draw, run });
        }
    }
    Some(
        Gallery::new((56.0, 38.0), 7)
            .part("Theme Styles", choices)
            .selected(chosen)
            .rows(&[C::FormatObjectDialog]),
    )
}

fn line_sample(samples: &Samples, size: (f64, f64), run: Run) -> DrawTile {
    samples.tile(Frame::of(size.0, size.1).margins(0.0, 0.0), move |editor| {
        let anchor = Anchor {
            horizontal: (HorizontalBase::Page, Place::Offset(pixels_to_emu(8.0))),
            vertical: (
                VerticalBase::Page,
                Place::Offset(pixels_to_emu(size.1 / 2.0)),
            ),
            wrap: TextWrap::None,
            ..Anchor::default()
        };
        let length = pixels_to_emu(size.0 - 16.0);
        let mut line = Drawing::shape("line", (length, 0), "Line", &ShapeLook::line(false));
        line.set_anchor(Some(&anchor));
        editor.insert_drawing(line, Action::InsertShape);
        run(editor);
    })
}

/// Gives the selected object an effect, in the place of those of its kind.
fn change_effects(editor: &mut Editor, apply: impl FnOnce(&mut Effects)) {
    change(editor, |drawing| {
        let now = drawing.part("spPr").and_then(Effects::find);
        let mut effects = now.unwrap_or_default();
        apply(&mut effects);
        drawing.set_look(&Effects::ELEMENTS, Some(effects.write()));
    });
}

fn change_solid(editor: &mut Editor, apply: impl FnOnce(&mut Scene3D, &mut Shape3D)) {
    change(editor, |drawing| {
        let find = |name| {
            drawing
                .part("spPr")
                .and_then(|props| props.child(Ns::A, name))
        };
        let mut scene = find("scene3d").map(Scene3D::read).unwrap_or_default();
        let mut shape = find("sp3d").map(Shape3D::read).unwrap_or_default();
        apply(&mut scene, &mut shape);
        let is_flat = scene == Scene3D::default() && shape == Shape3D::default();
        drawing.set_look(&["scene3d"], (!is_flat).then(|| scene.write()));
        drawing.set_look(&["sp3d"], (!is_flat).then(|| shape.write()));
    });
}

pub(super) fn effect_gallery(session: &Rc<WordSession>) -> Option<Gallery> {
    let (_, drawing) = selected(session)?;
    drawing.part("spPr")?;
    let samples = Samples::new(session);
    let size = (72.0, 60.0);
    let choice = |name: String, margin: f64, run: Run| Choice {
        name,
        draw: shape_tile(&samples, size, margin, "", Rc::clone(&run)),
        run,
    };
    let mut gallery = Gallery::new((52.0, 44.0), 7);
    let groups = [
        ("Shadow", EffectGroup::Shadow),
        ("Reflection", EffectGroup::Reflection),
        ("Glow", EffectGroup::Glow),
        ("Soft Edges", EffectGroup::SoftEdges),
    ];
    for (title, group) in groups {
        let choices = EffectPreset::all(group).into_iter().map(|preset| {
            let name = preset.name.clone();
            let run: Run = Rc::new(move |editor: &mut Editor| {
                change_effects(editor, |effects| preset.apply(effects));
            });
            choice(name, 16.0, run)
        });
        gallery = gallery.part(title, choices.collect());
    }
    let bevel = |name: String, bevel: Option<Bevel>| {
        let run: Run = Rc::new(move |editor: &mut Editor| {
            change_solid(editor, |_, shape| shape.top_bevel = bevel);
        });
        choice(name, 12.0, run)
    };
    let mut bevels = vec![bevel("No Bevel".into(), None)];
    let all = bevel_presets().into_iter();
    bevels.extend(all.map(|(name, value)| bevel(name.to_string(), Some(value))));
    gallery = gallery.part("Bevel", bevels);
    let cameras = CAMERAS.iter().map(|(camera, name)| {
        let run: Run = Rc::new(move |editor: &mut Editor| {
            change_solid(editor, |scene, _| {
                scene.camera = (*camera).into();
                (scene.rotation, scene.field_of_view) = (None, None);
            });
        });
        choice((*name).to_string(), 12.0, run)
    });
    Some(
        gallery
            .part("3-D Rotation", cameras.collect())
            .rows(&[C::FormatObjectDialog]),
    )
}

// ----- Fill and outline -----

fn color_of(fill: Option<&Fill>) -> Option<PaletteColor> {
    match fill? {
        Fill::None => Some(PaletteColor::None),
        Fill::Solid(color) => PaletteColor::from_drawing(color),
        _ => None,
    }
}

fn to_fill(color: PaletteColor) -> Fill {
    color.to_drawing().map_or(Fill::None, Fill::Solid)
}

pub(super) fn set_fill(editor: &mut Editor, color: PaletteColor) {
    change(editor, |drawing| {
        drawing.set_look(&FILLS, Some(to_fill(color).write()));
    });
}

fn line_of(drawing: &Drawing) -> Line {
    let props = drawing.part("spPr");
    let line = props.and_then(|props| props.child(Ns::A, "ln"));
    line.map(Line::read).unwrap_or_default()
}

fn change_line(editor: &mut Editor, apply: impl FnOnce(&mut Line)) {
    change(editor, |drawing| {
        let mut line = line_of(drawing);
        apply(&mut line);
        drawing.set_look(&["ln"], Some(line.write("ln")));
    });
}

pub(super) fn set_outline(editor: &mut Editor, color: PaletteColor) {
    change_line(editor, |line| line.fill = Some(to_fill(color)));
}

pub(super) fn fill_palette(
    editor: &WordEditor,
    session: &Rc<WordSession>,
    done: &Rc<dyn Fn()>,
) -> Option<Ref<Control>> {
    let (_, drawing) = selected(session)?;
    let fill = drawing.part("spPr").and_then(Fill::find);
    let palette = palette(
        editor,
        (false, Some("No Fill")),
        color_of(fill.as_ref()),
        done,
        set_fill,
        |editor, color| editor.remember_choice(WordFlyout::ShapeFill, color),
    );
    let stack = StackPanel::new();
    stack.children().add(palette);
    let more = Row::Other(
        "Gradient, Pattern and More\u{2026}".into(),
        "FormatPane",
        Rc::new(|editor| {
            editor.run(C::FormatObjectDialog);
        }),
    );
    add_rows(&stack, vec![more], editor, done);
    Some(stack.upcast())
}

const INK: u32 = 0xFF30_3030;

/// A line across a tile.
fn line_tile(draw: impl Fn(&mut DrawingContext, Rect) + 'static) -> DrawTile {
    Rc::new(move |context: &mut DrawingContext, area: Rect| {
        let paper = area.inflate(-1.0);
        context.draw_rectangle(
            Some(&brush(0xFFFF_FFFF)),
            None,
            paper,
            2.0,
            2.0,
            &Default::default(),
        );
        draw(context, area);
    })
}

/// The widths of outlines in points.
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
    (
        "Arrows at Both Ends",
        ArrowKind::Triangle,
        ArrowKind::Triangle,
    ),
    ("Open Arrow at the End", ArrowKind::None, ArrowKind::Arrow),
    (
        "Open Arrows at Both Ends",
        ArrowKind::Arrow,
        ArrowKind::Arrow,
    ),
    (
        "From a Dot to an Arrow",
        ArrowKind::Oval,
        ArrowKind::Triangle,
    ),
    ("Dots at Both Ends", ArrowKind::Oval, ArrowKind::Oval),
];

fn draw_weight(context: &mut DrawingContext, area: Rect, points: f64) {
    let y = area.y + area.height / 2.0;
    context.draw_line(
        &pen(INK, points * 96.0 / 72.0),
        Point::new(area.x + 5.0, y),
        Point::new(area.right() - 5.0, y),
    );
}

fn draw_dashes(context: &mut DrawingContext, area: Rect, kind: DashKind) {
    let (y, end) = (area.y + area.height / 2.0, area.right() - 5.0);
    let (pattern, pen) = (kind.pattern(), pen(INK, 2.0));
    let (mut x, mut index) = (area.x + 5.0, 0);
    while x < end {
        let length = pattern.get(index % pattern.len().max(1));
        let length = length.map_or(area.width, |length| length * 2.0);
        if index % 2 == 0 {
            context.draw_line(&pen, Point::new(x, y), Point::new((x + length).min(end), y));
        }
        (x, index) = (x + length, index + 1);
    }
}

fn draw_ends(context: &mut DrawingContext, area: Rect, head: ArrowKind, tail: ArrowKind) {
    let y = area.y + area.height / 2.0;
    let (left, right) = (area.x + 6.0, area.right() - 6.0);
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
                    let back = Point::new(x + toward * 6.0, y + side);
                    context.draw_line(&pen, Point::new(x, y), back);
                }
            }
        }
    }
}

pub(super) fn outline_flyout(
    editor: &WordEditor,
    session: &Rc<WordSession>,
    flyout: WordFlyout,
    done: &Rc<dyn Fn()>,
) -> Option<Ref<Control>> {
    let (_, drawing) = selected(session)?;
    drawing.part("spPr")?;
    let line = line_of(&drawing);
    let palette = palette(
        editor,
        (false, Some("No Outline")),
        color_of(line.fill.as_ref()),
        done,
        set_outline,
        move |editor, color| editor.remember_choice(flyout, color),
    );
    let stack = StackPanel::new();
    stack.set_spacing(4.0);
    stack.children().add(palette);
    let weights = WEIGHTS.iter().map(|points| {
        let points = *points;
        let draw = line_tile(move |context, area| draw_weight(context, area, points));
        let has_style = style_of(&drawing).is_some();
        Choice::new(format!("{points} pt"), draw, move |editor| {
            change_line(editor, |line| {
                line.width = Some((points * EMU_PER_POINT as f64) as i64);
                let is_hidden = line.fill == Some(Fill::None);
                if is_hidden || (line.fill.is_none() && !has_style) {
                    let accent = SchemeColor::Slot(SchemeSlot::Accent1);
                    line.fill = Some(Fill::Solid(DrawingColor::scheme(accent)));
                }
            });
        })
    });
    let dashes = DASHES.iter().map(|(name, kind)| {
        let kind = *kind;
        let draw = line_tile(move |context, area| draw_dashes(context, area, kind));
        Choice::new(*name, draw, move |editor| {
            change_line(editor, |line| line.dash = Some(LineDash::Preset(kind)));
        })
    });
    let mut gallery = Gallery::new((38.0, 24.0), 5)
        .part("Weight", weights.collect())
        .part("Dashes", dashes.collect());
    if drawing.is_line() {
        let arrows = ENDS.iter().map(|(name, head, tail)| {
            let (head, tail) = (*head, *tail);
            let draw = line_tile(move |context, area| draw_ends(context, area, head, tail));
            Choice::new(*name, draw, move |editor| {
                change_line(editor, |line| {
                    let end = |kind| Some(LineEnd::new(kind));
                    (line.head, line.tail) = (end(head), end(tail));
                });
            })
        });
        gallery = gallery.part("Arrows", arrows.collect());
    }
    let gallery = gallery.rows(&[C::FormatObjectDialog]).control(editor, done);
    gallery.set_horizontal_alignment(HorizontalAlignment::Left);
    stack.children().add(gallery);
    Some(stack.upcast())
}

// ----- Shapes -----

fn set_geometry(editor: &mut Editor, shape: PresetShape) {
    change(editor, |drawing| {
        let geometry = Geometry::preset(shape).write();
        drawing.set_look(&["custGeom", "prstGeom"], Some(geometry));
    });
}

/// All shapes: one is drawn on the page, or the selected one gets another outline.
pub(super) fn shape_picker(
    editor: &WordEditor,
    changes: bool,
    done: &Rc<dyn Fn()>,
) -> Ref<Control> {
    let shapes = ShapeGallery::new();
    // The buttons of presentations do nothing here.
    let categories: Vec<ShapeCategory> = ShapeCategory::all()
        .filter(|category| !matches!(category, ShapeCategory::ActionButtons))
        .collect();
    shapes.set_categories(&categories);
    if changes {
        let (weak, own) = (editor.to_ref().downgrade(), shapes.downgrade());
        shapes
            .gallery()
            .previewed(move |index| {
                let editor = weak.upgrade();
                let Some(session) = editor.and_then(|editor| editor.session()) else {
                    return;
                };
                let shape = index
                    .zip(own.upgrade())
                    .and_then(|(index, shapes)| shapes.shape_at(index));
                match shape {
                    Some(shape) => {
                        session.preview(Some(&|editor: &mut Editor| set_geometry(editor, shape)));
                    }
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
                    session.preview(None);
                    session.edit(|editor| set_geometry(editor, shape));
                }
            } else {
                let tool = WordTool::Shape(shape.name().to_owned());
                editor.canvas().set_tool(tool);
            }
            editor.canvas().focus();
        })
        .detach();
    let scroll = ScrollViewer::new();
    scroll.set_max_height(460.0);
    scroll.set_content(Some(Rc::new(shapes)));
    if changes {
        return scroll.upcast();
    }
    let stack = StackPanel::new();
    stack.children().add(scroll);
    let tool = |text: &str, icon, tool: fn() -> WordTool| {
        let run = move |editor: &WordEditor| {
            editor.canvas().set_tool(tool());
        };
        Row::Other(text.to_owned(), icon, Rc::new(run))
    };
    let rows = vec![
        tool("Arrow", "Shapes", || WordTool::Shape("lineArrow".into())),
        tool("Text Box", "TextBox", || WordTool::TextBox),
    ];
    add_rows(&stack, rows, editor, done);
    stack.upcast()
}

// ----- Pictures -----

/// The selected picture in an area, changed by a choice.
fn picture_tile(
    samples: &Samples,
    picture: &Drawing,
    size: (f64, f64),
    margin: f64,
    run: Run,
) -> DrawTile {
    let room = (size.0 - 2.0 * margin, size.1 - 2.0 * margin);
    let (width, height) = (picture.width.max(1) as f64, picture.height.max(1) as f64);
    let scale = (pixels_to_emu(room.0) as f64 / width).min(pixels_to_emu(room.1) as f64 / height);
    let (width, height) = ((width * scale) as i64, (height * scale) as i64);
    let mut copy = picture.clone();
    copy.set_rotation(0);
    copy.set_size(width, height);
    copy.set_anchor(Some(&Anchor {
        horizontal: (
            HorizontalBase::Page,
            Place::Offset((pixels_to_emu(size.0) - width) / 2),
        ),
        vertical: (
            VerticalBase::Page,
            Place::Offset((pixels_to_emu(size.1) - height) / 2),
        ),
        wrap: TextWrap::None,
        ..Anchor::default()
    }));
    samples.tile(Frame::of(size.0, size.1).margins(0.0, 0.0), move |editor| {
        editor.insert_drawing(copy.clone(), Action::InsertPicture);
        run(editor);
    })
}

/// The selected picture, if it is one.
fn selected_picture(session: &WordSession) -> Option<Drawing> {
    let (_, drawing) = selected(session)?;
    drawing.picture_resource().is_some().then_some(drawing)
}

fn give_picture_look(drawing: &mut Drawing, look: &PictureLook) {
    let Some(mut props) = drawing.part("spPr").map(ShapeProperties::read) else {
        return;
    };
    look.apply(&mut props);
    let (rotation, geometry) = (props.transform.map(|it| it.rotation), props.geometry);
    drawing.set_look(
        &["custGeom", "prstGeom"],
        geometry.as_ref().map(Geometry::write),
    );
    drawing.set_look(&["ln"], props.line.map(|line| line.write("ln")));
    let effects = props.effects.map(|effects| effects.write());
    drawing.set_look(&Effects::ELEMENTS, effects);
    drawing.set_look(&["scene3d"], props.scene.map(|scene| scene.write()));
    drawing.set_look(&["sp3d"], props.shape.map(|shape| shape.write()));
    if let Some(rotation) = rotation.filter(|rotation| *rotation != drawing.rotation()) {
        drawing.set_rotation(rotation);
    }
}

pub(super) fn picture_style_gallery(session: &Rc<WordSession>) -> Option<Gallery> {
    let mut picture = selected_picture(session)?;
    // The samples begin with the plain picture.
    for names in [&["ln"][..], &Effects::ELEMENTS, &["scene3d"], &["sp3d"]] {
        picture.set_look(names, None);
    }
    let samples = Samples::new(session);
    let choices = PictureLook::all().iter().map(|look| {
        let run: Run = Rc::new(move |editor: &mut Editor| {
            change(editor, |drawing| give_picture_look(drawing, look));
        });
        Choice {
            name: look.name.to_owned(),
            draw: picture_tile(&samples, &picture, (232.0, 184.0), 30.0, Rc::clone(&run)),
            run,
        }
    });
    Some(
        Gallery::new((66.0, 54.0), 6)
            .part("", choices.collect())
            .rows(&[C::FormatObjectDialog]),
    )
}

/// Another way for a picture to show its colors.
type PictureChange = (String, Rc<dyn Fn(&mut Blip)>);

fn change_blip(drawing: &mut Drawing, apply: &dyn Fn(&mut Blip)) {
    drawing.edit_part("blipFill", |fill| {
        let Some(element) = fill.child_mut(Ns::A, "blip") else {
            return;
        };
        let mut blip = Blip::read(element);
        apply(&mut blip);
        *element = blip.write();
    });
}

fn picture_gallery(
    session: &Rc<WordSession>,
    parts: Vec<(&str, Vec<PictureChange>)>,
    columns: i32,
) -> Option<Gallery> {
    let picture = selected_picture(session)?;
    let samples = Samples::new(session);
    let fill = picture.part("blipFill");
    let now = fill.and_then(|fill| fill.child(Ns::A, "blip"));
    let now = now.map(Blip::read).unwrap_or_default();
    let mut gallery = Gallery::new((56.0, 42.0), columns);
    let (mut chosen, mut index) = (None, 0);
    for (title, changes) in parts {
        let choices = changes.into_iter().map(|(name, apply)| {
            let mut changed = now.clone();
            apply(&mut changed);
            if chosen.is_none() && changed.effects == now.effects {
                chosen = Some(index);
            }
            index += 1;
            let run: Run = Rc::new(move |editor: &mut Editor| {
                change(editor, |drawing| change_blip(drawing, &*apply));
            });
            let draw = picture_tile(&samples, &picture, (128.0, 96.0), 3.0, Rc::clone(&run));
            Choice { name, draw, run }
        });
        let choices = choices.collect();
        gallery = gallery.part(title, choices);
    }
    Some(gallery.selected(chosen).rows(&[C::FormatObjectDialog]))
}

/// Puts an effect in the place of those of its kind; `None` only takes them away.
fn with_effect(
    blip: &mut Blip,
    is_kind: impl Fn(&PictureEffect) -> bool,
    effect: Option<PictureEffect>,
) {
    blip.effects.retain(|effect| !is_kind(effect));
    blip.effects.extend(effect);
}

pub(super) fn correction_gallery(session: &Rc<WordSession>) -> Option<Gallery> {
    let mut changes: Vec<PictureChange> = Vec::new();
    for contrast in [-40, -20, 0, 20, 40] {
        for brightness in [-40, -20, 0, 20, 40] {
            let name = format!("Brightness: {brightness:+}% Contrast: {contrast:+}%");
            let name = name.replace("+0%", "0%");
            let apply = move |blip: &mut Blip| {
                let effect = PictureEffect::Luminance {
                    brightness: brightness * 1_000,
                    contrast: contrast * 1_000,
                };
                let effect = ((brightness, contrast) != (0, 0)).then_some(effect);
                let is_kind = |effect: &_| matches!(effect, PictureEffect::Luminance { .. });
                with_effect(blip, is_kind, effect);
            };
            changes.push((name, Rc::new(apply)));
        }
    }
    picture_gallery(session, vec![("Brightness/Contrast", changes)], 5)
}

fn is_recolored(effect: &PictureEffect) -> bool {
    use PictureEffect as E;
    matches!(
        effect,
        E::Grayscale | E::BlackAndWhite(_) | E::Duotone(..) | E::ColorReplace(_)
    )
}

pub(super) fn recolor_gallery(session: &Rc<WordSession>) -> Option<Gallery> {
    use PictureEffect as E;
    let recolor = |name: &str, effect: Option<PictureEffect>| -> PictureChange {
        let apply = move |blip: &mut Blip| with_effect(blip, is_recolored, effect.clone());
        (name.to_owned(), Rc::new(apply))
    };
    let saturation = [0, 33, 66, 100, 200, 300, 400].map(|percent: i32| -> PictureChange {
        let apply = move |blip: &mut Blip| {
            let effect = E::Hsl {
                hue: 0,
                saturation: (percent - 100) * 1_000,
                luminance: 0,
            };
            let effect = (percent != 100).then_some(effect);
            with_effect(blip, |effect| matches!(effect, E::Hsl { .. }), effect);
        };
        (format!("Saturation: {percent}%"), Rc::new(apply))
    });
    let rgb = DrawingColor::rgb;
    let (black, white) = (rgb(0), rgb(0xFF_FFFF));
    let mut colors = vec![
        recolor("No Recolor", None),
        recolor("Grayscale", Some(E::Grayscale)),
        recolor("Sepia", Some(E::Duotone(rgb(0x2B_1D0E), rgb(0xF6_E7C8)))),
        recolor("Washout", Some(E::Duotone(rgb(0x9A_9A9A), white.clone()))),
        recolor("Black and White: 25%", Some(E::BlackAndWhite(25_000))),
        recolor("Black and White: 50%", Some(E::BlackAndWhite(50_000))),
        recolor("Black and White: 75%", Some(E::BlackAndWhite(75_000))),
    ];
    let accents = &ShapeStyle::COLORS[1..];
    for (index, color) in accents.iter().enumerate() {
        let light = DrawingColor::scheme(*color).with(TransformKind::Tint, 45_000);
        let name = format!("Accent {}, Dark", index + 1);
        colors.push(recolor(&name, Some(E::Duotone(black.clone(), light))));
    }
    for (index, color) in accents.iter().enumerate() {
        let dark = DrawingColor::scheme(*color).with(TransformKind::Shade, 45_000);
        let name = format!("Accent {}, Light", index + 1);
        colors.push(recolor(&name, Some(E::Duotone(dark, white.clone()))));
    }
    let parts = vec![("Color Saturation", saturation.into()), ("Recolor", colors)];
    picture_gallery(session, parts, 7)
}

pub(super) fn transparency_gallery(session: &Rc<WordSession>) -> Option<Gallery> {
    let changes = [0, 15, 30, 50, 65, 80, 95].map(|percent: i32| -> PictureChange {
        let apply = move |blip: &mut Blip| {
            let effect = (percent > 0).then_some(PictureEffect::Opacity((100 - percent) * 1_000));
            let is_kind = |effect: &_| matches!(effect, PictureEffect::Opacity(_));
            with_effect(blip, is_kind, effect);
        };
        (format!("Transparency: {percent}%"), Rc::new(apply))
    });
    picture_gallery(session, vec![("", changes.into())], 7)
}
