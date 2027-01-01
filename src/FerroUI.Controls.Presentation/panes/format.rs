//! The pane with everything about the look of the selected shapes, or of the background.

use super::fill::{add_fill, opacity, palette_color, recolored, with_opacity, words, FillPlace, SeenFill, ACCENT};
use super::form::{Form, Number};
use super::Pane;
use crate::editor::PresentationEditor;
use ferroui_base::{Ref, WeakRef};
use ferroui_controls::Control;
use ferroui_controls_office::PaletteColor;
use ferroui_drawingml::color::{DrawingColor, TransformKind};
use ferroui_drawingml::effect::{Effects, InnerShadow, OuterShadow, Reflection};
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::line::{
    ArrowKind, ArrowSize, CompoundLine, DashKind, Line, LineCap, LineDash, LineEnd, LineJoin,
};
use ferroui_drawingml::picture::{Alignment, PictureEffect};
use ferroui_drawingml::properties::{Appearance, ShapeProperties};
use ferroui_drawingml::text::{Autofit, BodyProperties, CharacterProperties, TextAnchor, TextWrap, VerticalText};
use ferroui_drawingml::three_d::{Bevel, BevelKind, Rotation3D, Scene3D, Shape3D};
use ferroui_drawingml::xml::Named;
use ferroui_openxml::units::{EMU_PER_INCH, EMU_PER_POINT};
use ferroui_openxml::SmallStr;
use ferroui_presentation::edit::Editor;
use ferroui_presentation::model::{Background, Shape, ShapeLock};
use ferroui_presentation::render::LaidShape;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

/// The editor of the pane, which the buttons for files need.
type HeldEditor = Rc<RefCell<Option<WeakRef<PresentationEditor>>>>;

pub(super) struct FormatPane {
    form: Form,
    control: Ref<Control>,
    editor: HeldEditor,
    changes: RefCell<Option<ferroui_base::reactive::Subscription>>,
}

impl Pane for FormatPane {
    fn control(&self) -> Ref<Control> {
        self.control.clone()
    }

    fn set_editor(&self, editor: Option<&PresentationEditor>) {
        *self.editor.borrow_mut() = editor.map(|editor| editor.to_ref().downgrade());
        let session = editor.and_then(|editor| editor.session());
        *self.changes.borrow_mut() = session.as_ref().map(|session| {
            let form = self.form.clone();
            session.changed(move |_| form.update())
        });
        self.form.set_session(session.as_ref());
    }
}

impl FormatPane {
    pub fn create() -> Rc<dyn Pane> {
        let form = Form::new();
        let editor: HeldEditor = Rc::default();
        add_background(&form, &editor);
        add_shape_fill(&form, &editor);
        add_line(&form);
        add_text_fill(&form);
        add_shadow(&form);
        add_glow(&form);
        add_bevel(&form);
        add_rotation(&form);
        add_picture(&form);
        add_size(&form);
        add_text_box(&form);
        add_alt_text(&form);
        let control = super::frame("Format", &editor, None, form.panel().clone().upcast()).upcast();
        Rc::new(Self { form, control, editor, changes: RefCell::default() })
    }
}

/// The first of the selected shapes, whose values are shown.
fn first(editor: &Editor) -> Option<Rc<LaidShape>> {
    let laid = editor.laid();
    editor.selection().shapes.first().and_then(|id| laid.shape(*id)).cloned()
}

fn look(editor: &Editor) -> Option<Rc<Appearance>> {
    first(editor).map(|laid| Rc::clone(&laid.appearance))
}

fn has_shapes(editor: &Editor) -> bool {
    !editor.selection().is_empty()
}

/// Whether the first shape has an outline that can be filled: a table and a connector have none.
fn has_area(editor: &Editor) -> bool {
    first(editor).is_some_and(|laid| {
        let content = &laid.shape.content;
        laid.table.is_none() && *content != ferroui_presentation::model::ShapeContent::Connector
    })
}

fn inches(emu: i64) -> f64 {
    emu as f64 / EMU_PER_INCH as f64
}

fn from_inches(inches: f64) -> i64 {
    (inches * EMU_PER_INCH as f64).round() as i64
}

fn points(emu: i64) -> f64 {
    emu as f64 / EMU_PER_POINT as f64
}

fn from_points(points: f64) -> i64 {
    (points * EMU_PER_POINT as f64).round() as i64
}

fn degrees(angle: i32) -> f64 {
    f64::from(angle) / 60_000.0
}

fn from_degrees(degrees: f64) -> i32 {
    (degrees.rem_euclid(360.0) * 60_000.0).round() as i32
}

fn names_of<T: Named + std::fmt::Debug>() -> Vec<String> {
    T::NAMES.iter().map(|(value, _)| words(&format!("{value:?}"))).collect()
}

fn index_of<T: Named + PartialEq>(value: T) -> Option<usize> {
    T::NAMES.iter().position(|(known, _)| *known == value)
}

/// A choice between all values of an enumeration of the markup.
fn choose<T: Named + PartialEq + std::fmt::Debug>(
    form: &Form,
    text: &str,
    get: impl Fn(&Editor) -> Option<T> + 'static,
    set: impl Fn(&mut Editor, T) + 'static,
) {
    let names = names_of::<T>();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    form.choice(
        text,
        &names,
        move |editor| index_of(get(editor)?),
        move |editor, index| {
            if let Some((value, _)) = T::NAMES.get(index) {
                set(editor, *value);
            }
        },
    );
}

/// Asks for the file of a picture for what is selected.
fn picture_of(editor: &HeldEditor) -> Option<Rc<dyn Fn()>> {
    let editor = Rc::clone(editor);
    Some(Rc::new(move || {
        let held = editor.borrow().as_ref().and_then(WeakRef::upgrade);
        if let Some(editor) = held {
            editor.fill_with_picture_file();
        }
    }))
}

fn add_background(form: &Form, editor: &HeldEditor) {
    let part = form.section("Background", true, |editor| !has_shapes(editor));
    part.check(
        "Hide background graphics",
        |editor| Some(!editor.sheet().shows_master_shapes()),
        |editor, hides| {
            editor.set_shows_master_shapes(!hides);
        },
    );
    let get = |editor: &Editor| -> Option<SeenFill> {
        let context = editor.document().context(&editor.sheet());
        context.background().map(|fill| (fill.value, fill.placeholder)).or(Some((Fill::None, None)))
    };
    let set = |editor: &mut Editor, fill: Fill| {
        let background = Background::Own { fill, effects: Some(Arc::default()), shades_to_title: false };
        editor.set_background(Some(&background), false);
    };
    add_fill(&part, &FillPlace { get: Rc::new(get), set: Rc::new(set), pick_picture: picture_of(editor) }, 5);
    part.action("Apply to All", |editor| {
        let sheet = editor.sheet();
        editor.set_background(sheet.background.as_ref(), true);
    });
    part.action("Reset Background", |editor| {
        editor.set_background(None, false);
    });
}

fn add_shape_fill(form: &Form, editor: &HeldEditor) {
    let part = form.section("Fill", true, has_area);
    let get = |editor: &Editor| -> Option<SeenFill> {
        Some(look(editor)?.fill.as_ref().map_or((Fill::None, None), |fill| (fill.value.clone(), fill.placeholder)))
    };
    let set = |editor: &mut Editor, fill: Fill| {
        editor.set_fill(&fill);
    };
    add_fill(&part, &FillPlace { get: Rc::new(get), set: Rc::new(set), pick_picture: picture_of(editor) }, 6);
}

fn seen_line(editor: &Editor) -> Option<Line> {
    Some(look(editor)?.line.as_ref().map(|line| line.value.clone()).unwrap_or_else(Line::none))
}

fn add_line(form: &Form) {
    let part = form.section("Line", false, |editor| first(editor).is_some_and(|laid| laid.table.is_none()));
    let get = |editor: &Editor| -> Option<SeenFill> {
        let look = look(editor)?;
        let line = look.line.as_ref();
        Some(line.map_or((Fill::None, None), |line| (line.value.fill.clone().unwrap_or(Fill::None), line.placeholder)))
    };
    let set = |editor: &mut Editor, fill: Fill| {
        editor.change_line(|line| line.fill = Some(fill.clone()));
    };
    add_fill(&part, &FillPlace { get: Rc::new(get), set: Rc::new(set), pick_picture: None }, 3);
    let rows = part.group(move |editor| get(editor).is_some_and(|(fill, _)| fill != Fill::None));
    rows.number(
        "Width",
        Number { step: 0.25, ..Number::POINTS },
        |editor| Some(points(seen_line(editor)?.width.unwrap_or(Line::DEFAULT_WIDTH))),
        |editor, width| {
            editor.change_line(|line| line.width = Some(from_points(width)));
        },
    );
    choose::<DashKind>(
        &rows,
        "Dash type",
        |editor| match seen_line(editor)?.dash {
            None => Some(DashKind::Solid),
            Some(LineDash::Preset(kind)) => Some(kind),
            Some(LineDash::Custom(_)) => None,
        },
        |editor, kind| {
            editor.change_line(|line| line.dash = Some(LineDash::Preset(kind)));
        },
    );
    choose::<CompoundLine>(
        &rows,
        "Compound type",
        |editor| Some(seen_line(editor)?.compound.unwrap_or(CompoundLine::Single)),
        |editor, compound| {
            editor.change_line(|line| line.compound = Some(compound));
        },
    );
    choose::<LineCap>(
        &rows,
        "Cap type",
        |editor| Some(seen_line(editor)?.cap.unwrap_or(LineCap::Flat)),
        |editor, cap| {
            editor.change_line(|line| line.cap = Some(cap));
        },
    );
    rows.choice(
        "Join type",
        &["Round", "Bevel", "Miter"],
        |editor| {
            Some(match seen_line(editor)?.join {
                None | Some(LineJoin::Round) => 0,
                Some(LineJoin::Bevel) => 1,
                Some(LineJoin::Miter(_)) => 2,
            })
        },
        |editor, join| {
            let join = [LineJoin::Round, LineJoin::Bevel, LineJoin::Miter(Some(800_000))][join.min(2)];
            editor.change_line(|line| line.join = Some(join));
        },
    );
    type End = fn(&mut Line) -> &mut Option<LineEnd>;
    let ends: [(&str, End); 2] = [("Begin", |line| &mut line.head), ("End", |line| &mut line.tail)];
    for (text, end) in ends {
        let seen = move |editor: &Editor| {
            Some((*end(&mut seen_line(editor)?)).unwrap_or_else(|| LineEnd::new(ArrowKind::None)))
        };
        let change = move |editor: &mut Editor, change: &dyn Fn(&mut LineEnd)| {
            let mut arrow = seen(editor).unwrap_or_else(|| LineEnd::new(ArrowKind::None));
            change(&mut arrow);
            editor.change_line(|line| *end(line) = Some(arrow));
        };
        choose::<ArrowKind>(
            &rows,
            &format!("{text} arrow"),
            move |editor| Some(seen(editor)?.kind),
            move |editor, kind| change(editor, &|end| end.kind = kind),
        );
        let sized = rows.group(move |editor| seen(editor).is_some_and(|end| end.kind != ArrowKind::None));
        let sizes = [ArrowSize::Small, ArrowSize::Medium, ArrowSize::Large];
        sized.choice(
            &format!("{text} size"),
            &["Small", "Medium", "Large"],
            move |editor| {
                sizes.iter().position(|size| *size == seen(editor).map_or(ArrowSize::Medium, |end| end.width))
            },
            move |editor, size| {
                let size = sizes[size.min(2)];
                change(editor, &|end| (end.width, end.length) = (size, size));
            },
        );
    }
}

fn add_text_fill(form: &Form) {
    let part = form.section("Text", false, |editor| editor.text_format().has_text);
    let get = |editor: &Editor| -> Option<SeenFill> {
        let format = editor.text_format();
        match format.characters.fill {
            Some(fill) => Some((fill, None)),
            None => {
                editor.text_color().map(|color| (Fill::Solid(DrawingColor::rgb(color.to_uint32() & 0xFF_FFFF)), None))
            }
        }
    };
    let set = |editor: &mut Editor, fill: Fill| {
        editor.format_characters("Font Color", &CharacterProperties { fill: Some(fill), ..Default::default() });
    };
    add_fill(&part, &FillPlace { get: Rc::new(get), set: Rc::new(set), pick_picture: None }, 3);
    part.heading("Outline");
    let line = |editor: &Editor| editor.text_format().characters.line.as_deref().cloned().unwrap_or_else(Line::none);
    let get = move |editor: &Editor| -> Option<SeenFill> { Some((line(editor).fill.unwrap_or(Fill::None), None)) };
    let change = move |editor: &mut Editor, change: &dyn Fn(&mut Line)| {
        let mut line = line(editor);
        change(&mut line);
        let line = Some(Arc::new(line));
        editor.format_characters("Text Outline", &CharacterProperties { line, ..Default::default() });
    };
    let set = move |editor: &mut Editor, fill: Fill| change(editor, &|line| line.fill = Some(fill.clone()));
    add_fill(&part, &FillPlace { get: Rc::new(get), set: Rc::new(set), pick_picture: None }, 2);
    part.number(
        "Width",
        Number { step: 0.25, ..Number::POINTS },
        move |editor| Some(points(line(editor).width.unwrap_or(Line::DEFAULT_WIDTH))),
        move |editor, width| change(editor, &|line| line.width = Some(from_points(width))),
    );
    part.number(
        "Character spacing",
        Number::POINTS.from(-100.0, 100.0),
        |editor| Some(f64::from(editor.text_format().characters.spacing.unwrap_or(0)) / 100.0),
        |editor, spacing| {
            let spacing = Some((spacing * 100.0).round() as i32);
            editor.format_characters("Character Spacing", &CharacterProperties { spacing, ..Default::default() });
        },
    );
}

fn effects(editor: &Editor) -> Option<Effects> {
    Some(look(editor)?.effects.as_ref().map(|effects| Effects::clone(&effects.value)).unwrap_or_default())
}

/// The shadows of the list: the angle and the distance, and whether it is inside.
const SHADOWS: [(&str, f64, f64, bool); 11] = [
    ("No shadow", 0.0, 0.0, false),
    ("Offset: Bottom Right", 45.0, 3.0, false),
    ("Offset: Bottom", 90.0, 3.0, false),
    ("Offset: Bottom Left", 135.0, 3.0, false),
    ("Offset: Right", 0.0, 3.0, false),
    ("Offset: Center", 0.0, 0.0, false),
    ("Offset: Left", 180.0, 3.0, false),
    ("Offset: Top Right", 315.0, 3.0, false),
    ("Offset: Top", 270.0, 3.0, false),
    ("Offset: Top Left", 225.0, 3.0, false),
    ("Inside", 225.0, 4.0, true),
];

fn preset_shadow(effects: &mut Effects, index: usize) {
    (effects.outer_shadow, effects.inner_shadow, effects.preset_shadow) = (None, None, None);
    let Some((_, angle, distance, is_inner)) = SHADOWS.get(index).filter(|_| index > 0) else { return };
    let color = DrawingColor::rgb(0).with(TransformKind::Alpha, if *is_inner { 50_000 } else { 40_000 });
    let (blur, distance, direction) = (from_points(4.0), from_points(*distance), from_degrees(*angle));
    if *is_inner {
        effects.inner_shadow = Some(Box::new(InnerShadow { color, blur: from_points(5.0), distance, direction }));
    } else {
        effects.outer_shadow = Some(Box::new(OuterShadow::new(color, blur, distance, direction)));
    }
}

/// The values that both kinds of shadows have.
struct Shadow<'a> {
    color: &'a mut DrawingColor,
    blur: &'a mut i64,
    distance: &'a mut i64,
    direction: &'a mut i32,
}

fn shadow(effects: &mut Effects) -> Option<Shadow<'_>> {
    if let Some(shadow) = &mut effects.outer_shadow {
        let OuterShadow { color, blur, distance, direction, .. } = &mut **shadow;
        return Some(Shadow { color, blur, distance, direction });
    }
    let InnerShadow { color, blur, distance, direction } = &mut **effects.inner_shadow.as_mut()?;
    Some(Shadow { color, blur, distance, direction })
}

fn change_shadow(editor: &mut Editor, change: impl Fn(Shadow<'_>)) {
    editor.change_effects(|effects| {
        if let Some(shadow) = shadow(effects) {
            change(shadow);
        }
    });
}

fn add_shadow(form: &Form) {
    let part = form.section("Shadow", false, |editor| first(editor).is_some_and(|laid| laid.table.is_none()));
    let names = SHADOWS.map(|(name, ..)| name);
    part.choice(
        "Presets",
        &names,
        |editor| {
            let effects = effects(editor)?;
            match (&effects.outer_shadow, &effects.inner_shadow) {
                (None, None) => Some(0),
                (Some(shadow), _) => SHADOWS
                    .iter()
                    .position(|(_, angle, distance, is_inner)| {
                        let is_same = from_degrees(*angle) == shadow.direction || *distance == 0.0;
                        !is_inner && (*distance > 0.0) == (shadow.distance > 0) && is_same
                    })
                    .filter(|index| *index > 0),
                (None, Some(_)) => Some(SHADOWS.len() - 1),
            }
        },
        |editor, index| {
            editor.change_effects(|effects| preset_shadow(effects, index));
        },
    );
    let rows = part.group(|editor| effects(editor).is_some_and(|mut effects| shadow(&mut effects).is_some()));
    rows.color(
        "Color",
        None,
        |editor| {
            let mut effects = effects(editor)?;
            let color = shadow(&mut effects)?.color.clone();
            Some(palette_color(editor, &color, None))
        },
        |editor, color| {
            change_shadow(editor, |shadow| {
                if let Some(color) = recolored(color, Some(shadow.color)) {
                    *shadow.color = color;
                }
            });
        },
    );
    rows.number(
        "Transparency",
        Number::PERCENT,
        |editor| Some(100.0 - opacity(shadow(&mut effects(editor)?)?.color)),
        |editor, percent| {
            change_shadow(editor, |shadow| *shadow.color = with_opacity(shadow.color.clone(), 100.0 - percent));
        },
    );
    rows.number(
        "Blur",
        Number::POINTS.from(0.0, 100.0),
        |editor| Some(points(*shadow(&mut effects(editor)?)?.blur)),
        |editor, blur| change_shadow(editor, |shadow| *shadow.blur = from_points(blur)),
    );
    rows.number(
        "Angle",
        Number::DEGREES.from(0.0, 359.9),
        |editor| Some(degrees(*shadow(&mut effects(editor)?)?.direction)),
        |editor, angle| change_shadow(editor, |shadow| *shadow.direction = from_degrees(angle)),
    );
    rows.number(
        "Distance",
        Number::POINTS.from(0.0, 200.0),
        |editor| Some(points(*shadow(&mut effects(editor)?)?.distance)),
        |editor, distance| change_shadow(editor, |shadow| *shadow.distance = from_points(distance)),
    );
    let sized = rows.group(|editor| effects(editor).is_some_and(|effects| effects.outer_shadow.is_some()));
    sized.number(
        "Size",
        Number::PERCENT.from(1.0, 200.0),
        |editor| Some(f64::from(effects(editor)?.outer_shadow?.scale.0) / 1_000.0),
        |editor, percent| {
            editor.change_effects(|effects| {
                if let Some(shadow) = &mut effects.outer_shadow {
                    let size = (percent * 1_000.0).round() as i32;
                    shadow.scale = (size, size);
                }
            });
        },
    );
}

/// How much of a shape its reflection shows, and how far it is away in points.
const REFLECTIONS: [(&str, i32, f64); 7] = [
    ("No reflection", 0, 0.0),
    ("Tight, touching", 35_000, 0.0),
    ("Half, touching", 55_500, 0.0),
    ("Full, touching", 90_000, 0.0),
    ("Tight, 4 pt offset", 38_500, 4.0),
    ("Half, 4 pt offset", 55_500, 4.0),
    ("Full, 4 pt offset", 90_000, 4.0),
];

fn add_glow(form: &Form) {
    let part = form.section("Reflection, Glow & Soft Edges", false, |editor| {
        first(editor).is_some_and(|laid| laid.table.is_none())
    });
    let names = REFLECTIONS.map(|(name, ..)| name);
    part.choice(
        "Reflection",
        &names,
        |editor| {
            let Some(reflection) = effects(editor)?.reflection else { return Some(0) };
            let is_same = |(_, end, distance): &(&str, i32, f64)| {
                *end == reflection.end.1 && from_points(*distance) == reflection.distance
            };
            REFLECTIONS.iter().position(is_same)
        },
        |editor, index| {
            let (_, end, distance) = REFLECTIONS[index.min(REFLECTIONS.len() - 1)];
            editor.change_effects(|effects| {
                effects.reflection = (index > 0).then(|| {
                    Box::new(Reflection {
                        blur: 6_350,
                        start: (50_000, 0),
                        end: (300, end),
                        distance: from_points(distance),
                        direction: 5_400_000,
                        fade_direction: 5_400_000,
                        scale: (100_000, -100_000),
                        skew: (0, 0),
                        alignment: Alignment::BottomLeft,
                        rotates_with_shape: false,
                    })
                });
            });
        },
    );
    part.number(
        "Glow size",
        Number::POINTS.from(0.0, 150.0),
        |editor| Some(effects(editor)?.glow.map_or(0.0, |glow| points(glow.1))),
        |editor, size| {
            editor.change_effects(|effects| {
                let color = effects.glow.take().map(|glow| glow.0);
                let color = color.or_else(|| Some(with_opacity(ACCENT.to_drawing()?, 40.0)));
                effects.glow = color.filter(|_| size > 0.0).map(|color| Box::new((color, from_points(size))));
            });
        },
    );
    let glow = part.group(|editor| effects(editor).is_some_and(|effects| effects.glow.is_some()));
    glow.color(
        "Glow color",
        None,
        |editor| Some(palette_color(editor, &effects(editor)?.glow?.0, None)),
        |editor, color| {
            editor.change_effects(|effects| {
                if let Some(glow) = &mut effects.glow {
                    if let Some(color) = recolored(color, Some(&glow.0)) {
                        glow.0 = color;
                    }
                }
            });
        },
    );
    glow.number(
        "Transparency",
        Number::PERCENT,
        |editor| Some(100.0 - opacity(&effects(editor)?.glow?.0)),
        |editor, percent| {
            editor.change_effects(|effects| {
                if let Some(glow) = &mut effects.glow {
                    glow.0 = with_opacity(glow.0.clone(), 100.0 - percent);
                }
            });
        },
    );
    part.number(
        "Soft edges",
        Number::POINTS.from(0.0, 100.0),
        |editor| Some(points(effects(editor)?.soft_edge.unwrap_or(0))),
        |editor, size| {
            editor.change_effects(|effects| effects.soft_edge = (size > 0.0).then(|| from_points(size)));
        },
    );
}

fn change_solid(editor: &mut Editor, change: impl Fn(&mut Shape3D)) {
    editor.change_shapes("3-D Format", |shape, laid| {
        let mut solid = laid.appearance.shape.as_deref().cloned().unwrap_or_default();
        change(&mut solid);
        let properties: &mut ShapeProperties = shape.properties_mut();
        properties.shape = Some(Arc::new(solid));
        if properties.scene.is_none() {
            // Without a light there is nothing to see of a bevel.
            properties.scene = laid.appearance.scene.clone().or_else(|| Some(Arc::new(Scene3D::default())));
        }
    });
}

fn solid(editor: &Editor) -> Option<Shape3D> {
    Some(look(editor)?.shape.as_deref().cloned().unwrap_or_default())
}

/// The names of materials and of lights in the markup, with those for people.
const MATERIALS: [(&str, &str); 11] = [
    ("matte", "Matte"),
    ("warmMatte", "Warm Matte"),
    ("plastic", "Plastic"),
    ("metal", "Metal"),
    ("dkEdge", "Dark Edge"),
    ("softEdge", "Soft Edge"),
    ("flat", "Flat"),
    ("legacyWireframe", "Wire Frame"),
    ("powder", "Powder"),
    ("translucentPowder", "Translucent Powder"),
    ("clear", "Clear"),
];
const LIGHTS: [(&str, &str); 15] = [
    ("threePt", "Three Point"),
    ("balanced", "Balanced"),
    ("soft", "Soft"),
    ("harsh", "Harsh"),
    ("flood", "Flood"),
    ("contrasting", "Contrasting"),
    ("morning", "Morning"),
    ("sunrise", "Sunrise"),
    ("sunset", "Sunset"),
    ("chilly", "Chilly"),
    ("freezing", "Freezing"),
    ("flat", "Flat"),
    ("twoPt", "Two Point"),
    ("glow", "Glow"),
    ("brightRoom", "Bright Room"),
];

fn add_bevel(form: &Form) {
    let part = form.section("3-D Format", false, has_area);
    let mut kinds = vec!["No bevel".to_owned()];
    kinds.extend(names_of::<BevelKind>());
    let kinds: Vec<&str> = kinds.iter().map(String::as_str).collect();
    type Side = fn(&mut Shape3D) -> &mut Option<Bevel>;
    let sides: [(&str, Side); 2] = [("Top", |solid| &mut solid.top_bevel), ("Bottom", |solid| &mut solid.bottom_bevel)];
    for (text, side) in sides {
        part.choice(
            &format!("{text} bevel"),
            &kinds,
            move |editor| match side(&mut solid(editor)?) {
                Some(bevel) => index_of(bevel.kind).map(|index| index + 1),
                None => Some(0),
            },
            move |editor, index| {
                change_solid(editor, |solid| {
                    let bevel = side(solid);
                    let kind =
                        index.checked_sub(1).and_then(|index| BevelKind::NAMES.get(index)).map(|(kind, _)| *kind);
                    let size = bevel.as_ref().map_or((76_200, 76_200), |bevel| (bevel.width, bevel.height));
                    *bevel = kind.map(|kind| Bevel { kind, width: size.0, height: size.1 });
                });
            },
        );
        let sized = part.group(move |editor| solid(editor).is_some_and(|mut solid| side(&mut solid).is_some()));
        type Length = fn(&mut Bevel) -> &mut i64;
        let lengths: [(&str, Length); 2] = [("Width", |bevel| &mut bevel.width), ("Height", |bevel| &mut bevel.height)];
        for (text, length) in lengths {
            sized.number(
                text,
                Number::POINTS,
                move |editor| Some(points(*length(side(&mut solid(editor)?).as_mut()?))),
                move |editor, value| {
                    change_solid(editor, |solid| {
                        if let Some(bevel) = side(solid) {
                            *length(bevel) = from_points(value);
                        }
                    });
                },
            );
        }
    }
    type Measure = (fn(&mut Shape3D) -> &mut i64, fn(&mut Shape3D) -> &mut Option<DrawingColor>);
    let measures: [(&str, Measure); 2] = [
        ("Depth", (|solid| &mut solid.depth, |solid| &mut solid.depth_color)),
        ("Contour", (|solid| &mut solid.contour_width, |solid| &mut solid.contour_color)),
    ];
    for (text, (size, color)) in measures {
        part.number(
            text,
            Number::POINTS,
            move |editor| Some(points(*size(&mut solid(editor)?))),
            move |editor, value| change_solid(editor, |solid| *size(solid) = from_points(value)),
        );
        part.color(
            &format!("{text} color"),
            Some("Automatic"),
            move |editor| {
                let mut solid = solid(editor)?;
                Some(color(&mut solid).as_ref().map_or(PaletteColor::None, |own| palette_color(editor, own, None)))
            },
            move |editor, chosen| change_solid(editor, |solid| *color(solid) = chosen.to_drawing()),
        );
    }
    let names = MATERIALS.map(|(_, name)| name);
    part.choice(
        "Material",
        &names,
        |editor| {
            let material = solid(editor)?.material.unwrap_or_else(|| SmallStr::new("warmMatte"));
            MATERIALS.iter().position(|(name, _)| *name == &*material)
        },
        |editor, index| {
            let name = MATERIALS[index.min(MATERIALS.len() - 1)].0;
            change_solid(editor, |solid| solid.material = Some(SmallStr::new(name)));
        },
    );
    let names = LIGHTS.map(|(_, name)| name);
    part.choice(
        "Lighting",
        &names,
        |editor| {
            let scene = look(editor)?.scene.as_deref().cloned().unwrap_or_default();
            LIGHTS.iter().position(|(name, _)| *name == &*scene.light)
        },
        |editor, index| {
            let name = LIGHTS[index.min(LIGHTS.len() - 1)].0;
            change_scene(editor, |scene| scene.light = SmallStr::new(name));
        },
    );
}

fn change_scene(editor: &mut Editor, change: impl Fn(&mut Scene3D)) {
    editor.change_shapes("3-D Rotation", |shape, laid| {
        let mut scene = laid.appearance.scene.as_deref().cloned().unwrap_or_default();
        change(&mut scene);
        shape.properties_mut().scene = Some(Arc::new(scene));
    });
}

/// The cameras of the list with the names in the markup.
const CAMERAS: [(&str, &str); 20] = [
    ("orthographicFront", "No Rotation"),
    ("isometricLeftDown", "Isometric: Left Down"),
    ("isometricRightUp", "Isometric: Right Up"),
    ("isometricTopUp", "Isometric: Top Up"),
    ("isometricBottomDown", "Isometric: Bottom Down"),
    ("isometricOffAxis1Left", "Off Axis 1: Left"),
    ("isometricOffAxis1Right", "Off Axis 1: Right"),
    ("isometricOffAxis1Top", "Off Axis 1: Top"),
    ("isometricOffAxis2Left", "Off Axis 2: Left"),
    ("isometricOffAxis2Right", "Off Axis 2: Right"),
    ("isometricOffAxis2Top", "Off Axis 2: Top"),
    ("perspectiveFront", "Perspective: Front"),
    ("perspectiveLeft", "Perspective: Left"),
    ("perspectiveRight", "Perspective: Right"),
    ("perspectiveBelow", "Perspective: Below"),
    ("perspectiveAbove", "Perspective: Above"),
    ("perspectiveRelaxedModerately", "Perspective: Relaxed Moderately"),
    ("perspectiveRelaxed", "Perspective: Relaxed"),
    ("perspectiveContrastingLeftFacing", "Perspective: Contrasting Left"),
    ("perspectiveContrastingRightFacing", "Perspective: Contrasting Right"),
];

fn add_rotation(form: &Form) {
    let part = form.section("3-D Rotation", false, has_area);
    let names = CAMERAS.map(|(_, name)| name);
    part.choice(
        "Presets",
        &names,
        |editor| match look(editor)?.scene.as_deref() {
            Some(scene) if scene.rotation.is_some() => None,
            Some(scene) => CAMERAS.iter().position(|(name, _)| *name == &*scene.camera),
            None => Some(0),
        },
        |editor, index| {
            let name = CAMERAS[index.min(CAMERAS.len() - 1)].0;
            change_scene(editor, |scene| {
                (scene.camera, scene.rotation, scene.field_of_view) = (SmallStr::new(name), None, None);
            });
        },
    );
    type Angle = fn(&mut Rotation3D) -> &mut i32;
    let angles: [(&str, Angle); 3] = [
        ("X rotation", |rotation| &mut rotation.longitude),
        ("Y rotation", |rotation| &mut rotation.latitude),
        ("Z rotation", |rotation| &mut rotation.revolution),
    ];
    for (text, angle) in angles {
        part.number(
            text,
            Number::DEGREES.from(0.0, 359.9),
            move |editor| {
                let look = look(editor)?;
                let mut rotation = look.scene.as_deref().map(Scene3D::seen_rotation).unwrap_or_default();
                Some(degrees(*angle(&mut rotation)))
            },
            move |editor, degrees| {
                change_scene(editor, |scene| {
                    let mut rotation = scene.seen_rotation();
                    *angle(&mut rotation) = from_degrees(degrees);
                    scene.rotation = Some(rotation);
                });
            },
        );
    }
    part.number(
        "Perspective",
        Number::DEGREES.from(0.0, 120.0),
        |editor| Some(degrees(look(editor)?.scene.as_deref().and_then(|scene| scene.field_of_view).unwrap_or(0))),
        |editor, angle| change_scene(editor, |scene| scene.field_of_view = Some(from_degrees(angle))),
    );
}

/// The brightness and the contrast of a picture.
fn corrections(shape: &Shape) -> Option<(i32, i32)> {
    let effects = &shape.picture_fill()?.blip.effects;
    let found = effects.iter().find_map(|effect| match effect {
        PictureEffect::Luminance { brightness, contrast } => Some((*brightness, *contrast)),
        _ => None,
    });
    Some(found.unwrap_or_default())
}

fn add_picture(form: &Form) {
    let is_picture = |editor: &Editor| first(editor).is_some_and(|laid| laid.shape.picture_fill().is_some());
    let part = form.section("Picture", true, is_picture);
    let signed = Number { minimum: -100.0, ..Number::PERCENT };
    part.number(
        "Brightness",
        signed,
        |editor| Some(f64::from(corrections(&first(editor)?.shape)?.0) / 1_000.0),
        |editor, value| {
            let contrast = first(editor).and_then(|laid| corrections(&laid.shape)).unwrap_or_default().1;
            editor.correct_pictures((value * 1_000.0).round() as i32, contrast);
        },
    );
    part.number(
        "Contrast",
        signed,
        |editor| Some(f64::from(corrections(&first(editor)?.shape)?.1) / 1_000.0),
        |editor, value| {
            let brightness = first(editor).and_then(|laid| corrections(&laid.shape)).unwrap_or_default().0;
            editor.correct_pictures(brightness, (value * 1_000.0).round() as i32);
        },
    );
    part.choice(
        "Recolor",
        &["No Recolor", "Grayscale", "Black and White", "Washout", "Accent 1"],
        |editor| {
            let laid = first(editor)?;
            let effects = &laid.shape.picture_fill()?.blip.effects;
            let found = effects.iter().find_map(|effect| match effect {
                PictureEffect::Grayscale => Some(1),
                PictureEffect::BlackAndWhite(_) => Some(2),
                PictureEffect::Luminance { brightness: 70_000, contrast: -70_000 } => Some(3),
                PictureEffect::Duotone(..) => Some(4),
                _ => None,
            });
            found.or(Some(0))
        },
        |editor, index| {
            let accent = ACCENT.to_drawing();
            editor.change_pictures("Recolor", |fill| {
                fill.blip.effects.retain(|effect| {
                    let is_recolored = matches!(
                        effect,
                        PictureEffect::Grayscale
                            | PictureEffect::BlackAndWhite(_)
                            | PictureEffect::Duotone(..)
                            | PictureEffect::Luminance { brightness: 70_000, contrast: -70_000 }
                    );
                    !is_recolored
                });
                let effect = match index {
                    1 => PictureEffect::Grayscale,
                    2 => PictureEffect::BlackAndWhite(50_000),
                    3 => PictureEffect::Luminance { brightness: 70_000, contrast: -70_000 },
                    4 => match &accent {
                        Some(accent) => PictureEffect::Duotone(
                            accent.clone().with(TransformKind::Shade, 45_000),
                            accent.clone().with(TransformKind::Tint, 20_000),
                        ),
                        None => return,
                    },
                    _ => return,
                };
                fill.blip.effects.push(effect);
            });
        },
    );
    part.number(
        "Transparency",
        Number::PERCENT,
        |editor| Some(100.0 - first(editor)?.shape.picture_fill()?.blip.opacity() * 100.0),
        |editor, percent| {
            editor.change_pictures("Picture Transparency", |fill| fill.blip.set_opacity(1.0 - percent / 100.0));
        },
    );
}

fn add_size(form: &Form) {
    let part = form.section("Size & Position", false, has_shapes);
    for (text, is_height) in [("Height", true), ("Width", false)] {
        part.number(
            text,
            Number::INCHES.from(0.0, 500.0),
            move |editor| {
                let bounds = first(editor)?.transform.bounds;
                Some(inches(if is_height { bounds.height } else { bounds.width }))
            },
            move |editor, length| {
                let length = Some(from_inches(length));
                let keeps = first(editor).is_some_and(|laid| laid.shape.is_locked(ShapeLock::ChangeAspect));
                let (width, height) = if is_height { (None, length) } else { (length, None) };
                editor.set_size(width, height, keeps);
            },
        );
    }
    part.number(
        "Rotation",
        Number::DEGREES,
        |editor| Some(degrees(first(editor)?.transform.rotation)),
        |editor, degrees| {
            editor.set_rotation(degrees);
        },
    );
    part.check(
        "Lock aspect ratio",
        |editor| Some(first(editor)?.shape.is_locked(ShapeLock::ChangeAspect)),
        |editor, locks| {
            editor.change_shapes("Lock Aspect Ratio", |shape, _| shape.set_lock(ShapeLock::ChangeAspect, locks));
        },
    );
    for (text, is_vertical) in [("Horizontal position", false), ("Vertical position", true)] {
        part.number(
            text,
            Number::INCHES,
            move |editor| {
                let bounds = first(editor)?.transform.bounds;
                Some(inches(if is_vertical { bounds.y } else { bounds.x }))
            },
            move |editor, place| {
                let Some(bounds) = first(editor).map(|laid| laid.transform.bounds) else { return };
                let by = from_inches(place) - if is_vertical { bounds.y } else { bounds.x };
                let (x, y) = if is_vertical { (0, by) } else { (by, 0) };
                editor.move_shapes(x, y);
            },
        );
    }
}

fn add_text_box(form: &Form) {
    let part = form.section("Text Box", false, |editor| editor.text_format().has_text);
    let body = |editor: &Editor| editor.text_format().body;
    let anchors = [TextAnchor::Top, TextAnchor::Center, TextAnchor::Bottom];
    part.choice(
        "Vertical alignment",
        &["Top", "Middle", "Bottom"],
        move |editor| anchors.iter().position(|anchor| *anchor == body(editor).anchor.unwrap_or(TextAnchor::Top)),
        move |editor, index| {
            editor.anchor_text(anchors[index.min(2)]);
        },
    );
    choose::<VerticalText>(
        &part,
        "Text direction",
        move |editor| Some(body(editor).vertical.unwrap_or_default()),
        |editor, direction| {
            editor.turn_text(direction);
        },
    );
    let own = part.group(|editor| editor.selected_table().is_none());
    own.choice(
        "Autofit",
        &["Do not Autofit", "Shrink text on overflow", "Resize shape to fit text"],
        move |editor| {
            Some(match body(editor).autofit {
                None | Some(Autofit::None) => 0,
                Some(Autofit::Shrink { .. }) => 1,
                Some(Autofit::Shape) => 2,
            })
        },
        |editor, index| {
            let shrink = Autofit::Shrink { font_scale: 100_000, line_reduction: 0 };
            editor.set_autofit([Autofit::None, shrink, Autofit::Shape][index.min(2)]);
        },
    );
    let (wide, high) = BodyProperties::INSETS;
    type Margin = fn(&mut BodyProperties) -> &mut Option<i64>;
    let margins: [(&str, Margin, i64); 4] = [
        ("Left margin", |body| &mut body.left, wide),
        ("Right margin", |body| &mut body.right, wide),
        ("Top margin", |body| &mut body.top, high),
        ("Bottom margin", |body| &mut body.bottom, high),
    ];
    for (text, margin, usual) in margins {
        own.number(
            text,
            Number { step: 0.05, ..Number::INCHES.from(0.0, 22.0) },
            move |editor| Some(inches(margin(&mut body(editor)).unwrap_or(usual))),
            move |editor, length| {
                editor.change_text_box("Text Margins", |body| *margin(body) = Some(from_inches(length)));
            },
        );
    }
    own.check(
        "Wrap text in shape",
        move |editor| Some(body(editor).wrap != Some(TextWrap::None)),
        |editor, wraps| {
            let wrap = Some(if wraps { TextWrap::Square } else { TextWrap::None });
            editor.change_text_box("Wrap Text", |body| body.wrap = wrap);
        },
    );
    own.number(
        "Columns",
        Number { minimum: 1.0, maximum: 16.0, step: 1.0, format: "0" },
        move |editor| Some(f64::from(body(editor).columns.unwrap_or(1).max(1))),
        move |editor, count| {
            let spacing = body(editor).column_spacing.unwrap_or(0);
            editor.set_columns(count as i32, spacing);
        },
    );
    own.number(
        "Column spacing",
        Number::INCHES.from(0.0, 22.0),
        move |editor| Some(inches(body(editor).column_spacing.unwrap_or(0))),
        move |editor, spacing| {
            let count = body(editor).columns.unwrap_or(1);
            editor.set_columns(count, from_inches(spacing));
        },
    );
}

fn add_alt_text(form: &Form) {
    let part = form.section("Alt Text", false, has_shapes);
    part.text(
        "",
        3,
        |editor| {
            first(editor).and_then(|laid| laid.shape.description.as_deref().map(str::to_owned)).unwrap_or_default()
        },
        |editor, text| {
            let known = first(editor).and_then(|laid| laid.shape.description.as_deref().map(str::to_owned));
            if known.unwrap_or_default() != text {
                editor.set_alt_text(text);
            }
        },
    );
}
