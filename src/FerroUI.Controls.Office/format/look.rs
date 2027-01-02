//! The sections for the look of shapes: their fill, their line, their effects and their depth.

use super::fill::{add_fill, opacity, palette_color, recolored, with_opacity, FillPlace, SeenFill, ACCENT};
use super::form::{Form, Number};
use super::{words, FormatLook, FormatSession};
use crate::PaletteColor;
use ferroui_drawingml::color::DrawingColor;
use ferroui_drawingml::effect::{Effects, InnerShadow, OuterShadow};
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::line::{
    ArrowKind, ArrowSize, CompoundLine, DashKind, Line, LineCap, LineDash, LineEnd, LineJoin,
};
use ferroui_drawingml::looks::{EffectGroup, EffectPreset, CAMERAS};
use ferroui_drawingml::three_d::{Bevel, BevelKind, Rotation3D, Scene3D, Shape3D};
use ferroui_drawingml::xml::Named;
use ferroui_openxml::units::EMU_PER_POINT;
use ferroui_openxml::SmallStr;
use std::rc::Rc;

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
pub fn choose<S: FormatSession, T: Named + PartialEq + std::fmt::Debug>(
    form: &Form<S>,
    text: &str,
    get: impl Fn(&S::Editor) -> Option<T> + 'static,
    set: impl Fn(&mut S::Editor, T) + 'static,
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

/// The fill of shapes. `pick_picture` asks for the file of a picture.
pub fn add_shape_fill<S: FormatLook>(form: &Form<S>, pick_picture: Option<Rc<dyn Fn()>>) {
    let part = form.section("Fill", true, S::has_area);
    let get = |editor: &S::Editor| -> Option<SeenFill> {
        let look = S::look(editor)?;
        let fill = look.fill.as_ref().map(|fill| (fill.value.clone(), fill.placeholder));
        fill.or_else(|| (!S::has_automatic_look(editor)).then_some((Fill::None, None)))
    };
    let set = |editor: &mut S::Editor, fill: Fill| {
        S::set_fill(editor, &fill);
    };
    let place = FillPlace::new(get, set).with_pictures(pick_picture);
    add_fill(&part, &place.with_automatic(S::has_automatic_look, S::clear_fill), 6);
}

fn seen_line<S: FormatLook>(editor: &S::Editor) -> Option<Line> {
    Some(S::look(editor)?.line.as_ref().map(|line| line.value.clone()).unwrap_or_else(Line::none))
}

pub fn add_line<S: FormatLook>(form: &Form<S>) {
    let part = form.section("Line", false, S::has_line);
    let get = |editor: &S::Editor| -> Option<SeenFill> {
        let look = S::look(editor)?;
        let fill = look.line.as_ref().map(|line| (line.value.fill.clone().unwrap_or(Fill::None), line.placeholder));
        fill.or_else(|| (!S::has_automatic_look(editor)).then_some((Fill::None, None)))
    };
    let set = |editor: &mut S::Editor, fill: Fill| {
        S::change_line(editor, &|line| line.fill = Some(fill.clone()));
    };
    add_fill(&part, &FillPlace::new(get, set).with_automatic(S::has_automatic_look, S::clear_line), 3);
    let rows = part.group(move |editor| get(editor).is_some_and(|(fill, _)| fill != Fill::None));
    rows.number(
        "Width",
        Number { step: 0.25, ..Number::POINTS },
        |editor| Some(points(seen_line::<S>(editor)?.width.unwrap_or(Line::DEFAULT_WIDTH))),
        |editor, width| {
            S::change_line(editor, &|line| line.width = Some(from_points(width)));
        },
    );
    choose::<S, DashKind>(
        &rows,
        "Dash type",
        |editor| match seen_line::<S>(editor)?.dash {
            None => Some(DashKind::Solid),
            Some(LineDash::Preset(kind)) => Some(kind),
            Some(LineDash::Custom(_)) => None,
        },
        |editor, kind| {
            S::change_line(editor, &|line| line.dash = Some(LineDash::Preset(kind)));
        },
    );
    choose::<S, CompoundLine>(
        &rows,
        "Compound type",
        |editor| Some(seen_line::<S>(editor)?.compound.unwrap_or(CompoundLine::Single)),
        |editor, compound| {
            S::change_line(editor, &|line| line.compound = Some(compound));
        },
    );
    choose::<S, LineCap>(
        &rows,
        "Cap type",
        |editor| Some(seen_line::<S>(editor)?.cap.unwrap_or(LineCap::Flat)),
        |editor, cap| {
            S::change_line(editor, &|line| line.cap = Some(cap));
        },
    );
    rows.choice(
        "Join type",
        &["Round", "Bevel", "Miter"],
        |editor| {
            Some(match seen_line::<S>(editor)?.join {
                None | Some(LineJoin::Round) => 0,
                Some(LineJoin::Bevel) => 1,
                Some(LineJoin::Miter(_)) => 2,
            })
        },
        |editor, join| {
            let join = [LineJoin::Round, LineJoin::Bevel, LineJoin::Miter(Some(800_000))][join.min(2)];
            S::change_line(editor, &|line| line.join = Some(join));
        },
    );
    type End = fn(&mut Line) -> &mut Option<LineEnd>;
    let ends: [(&str, End); 2] = [("Begin", |line| &mut line.head), ("End", |line| &mut line.tail)];
    for (text, end) in ends {
        let seen = move |editor: &S::Editor| {
            Some((*end(&mut seen_line::<S>(editor)?)).unwrap_or_else(|| LineEnd::new(ArrowKind::None)))
        };
        let change = move |editor: &mut S::Editor, change: &dyn Fn(&mut LineEnd)| {
            let mut arrow = seen(editor).unwrap_or_else(|| LineEnd::new(ArrowKind::None));
            change(&mut arrow);
            S::change_line(editor, &|line| *end(line) = Some(arrow));
        };
        choose::<S, ArrowKind>(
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

fn effects<S: FormatLook>(editor: &S::Editor) -> Option<Effects> {
    Some(S::look(editor)?.effects.as_ref().map(|effects| Effects::clone(&effects.value)).unwrap_or_default())
}

/// A list with the presets of an effect.
fn add_presets<S: FormatLook>(part: &Form<S>, text: &str, group: EffectGroup) {
    let presets: Rc<[EffectPreset]> = EffectPreset::all(group).into();
    let names: Vec<&str> = presets.iter().map(|preset| &*preset.name).collect();
    let known = Rc::clone(&presets);
    part.choice(
        text,
        &names,
        move |editor| {
            let effects = effects::<S>(editor)?;
            known.iter().position(|preset| preset.is_of(&effects))
        },
        {
            let presets = Rc::clone(&presets);
            move |editor, index| {
                if let Some(preset) = presets.get(index) {
                    S::change_effects(editor, &|effects| preset.apply(effects));
                }
            }
        },
    );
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

fn change_shadow<S: FormatLook>(editor: &mut S::Editor, change: impl Fn(Shadow<'_>)) {
    S::change_effects(editor, &|effects| {
        if let Some(shadow) = shadow(effects) {
            change(shadow);
        }
    });
}

pub fn add_shadow<S: FormatLook>(form: &Form<S>) {
    let part = form.section("Shadow", false, S::has_line);
    add_presets(&part, "Presets", EffectGroup::Shadow);
    let rows = part.group(|editor| effects::<S>(editor).is_some_and(|mut effects| shadow(&mut effects).is_some()));
    rows.color(
        "Color",
        None,
        |editor| {
            let mut effects = effects::<S>(editor)?;
            let color = shadow(&mut effects)?.color.clone();
            Some(palette_color::<S>(editor, &color, None))
        },
        |editor, color| {
            change_shadow::<S>(editor, |shadow| {
                if let Some(color) = recolored(color, Some(shadow.color)) {
                    *shadow.color = color;
                }
            });
        },
    );
    rows.number(
        "Transparency",
        Number::PERCENT,
        |editor| Some(100.0 - opacity(shadow(&mut effects::<S>(editor)?)?.color)),
        |editor, percent| {
            change_shadow::<S>(editor, |shadow| *shadow.color = with_opacity(shadow.color.clone(), 100.0 - percent));
        },
    );
    rows.number(
        "Blur",
        Number::POINTS.from(0.0, 100.0),
        |editor| Some(points(*shadow(&mut effects::<S>(editor)?)?.blur)),
        |editor, blur| change_shadow::<S>(editor, |shadow| *shadow.blur = from_points(blur)),
    );
    rows.number(
        "Angle",
        Number::DEGREES.from(0.0, 359.9),
        |editor| Some(degrees(*shadow(&mut effects::<S>(editor)?)?.direction)),
        |editor, angle| change_shadow::<S>(editor, |shadow| *shadow.direction = from_degrees(angle)),
    );
    rows.number(
        "Distance",
        Number::POINTS.from(0.0, 200.0),
        |editor| Some(points(*shadow(&mut effects::<S>(editor)?)?.distance)),
        |editor, distance| change_shadow::<S>(editor, |shadow| *shadow.distance = from_points(distance)),
    );
    let sized = rows.group(|editor| effects::<S>(editor).is_some_and(|effects| effects.outer_shadow.is_some()));
    sized.number(
        "Size",
        Number::PERCENT.from(1.0, 200.0),
        |editor| Some(f64::from(effects::<S>(editor)?.outer_shadow?.scale.0) / 1_000.0),
        |editor, percent| {
            S::change_effects(editor, &|effects| {
                if let Some(shadow) = &mut effects.outer_shadow {
                    let size = (percent * 1_000.0).round() as i32;
                    shadow.scale = (size, size);
                }
            });
        },
    );
}

pub fn add_glow<S: FormatLook>(form: &Form<S>) {
    let part = form.section("Reflection, Glow & Edges", false, S::has_line);
    add_presets(&part, "Reflection", EffectGroup::Reflection);
    add_presets(&part, "Glow", EffectGroup::Glow);
    part.number(
        "Glow size",
        Number::POINTS.from(0.0, 150.0),
        |editor| Some(effects::<S>(editor)?.glow.map_or(0.0, |glow| points(glow.1))),
        |editor, size| {
            S::change_effects(editor, &|effects| {
                let color = effects.glow.take().map(|glow| glow.0);
                let color = color.or_else(|| Some(with_opacity(ACCENT.to_drawing()?, 40.0)));
                effects.glow = color.filter(|_| size > 0.0).map(|color| Box::new((color, from_points(size))));
            });
        },
    );
    let glow = part.group(|editor| effects::<S>(editor).is_some_and(|effects| effects.glow.is_some()));
    glow.color(
        "Glow color",
        None,
        |editor| Some(palette_color::<S>(editor, &effects::<S>(editor)?.glow?.0, None)),
        |editor, color| {
            S::change_effects(editor, &|effects| {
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
        |editor| Some(100.0 - opacity(&effects::<S>(editor)?.glow?.0)),
        |editor, percent| {
            S::change_effects(editor, &|effects| {
                if let Some(glow) = &mut effects.glow {
                    glow.0 = with_opacity(glow.0.clone(), 100.0 - percent);
                }
            });
        },
    );
    part.number(
        "Soft edges",
        Number::POINTS.from(0.0, 100.0),
        |editor| Some(points(effects::<S>(editor)?.soft_edge.unwrap_or(0))),
        |editor, size| {
            S::change_effects(editor, &|effects| effects.soft_edge = (size > 0.0).then(|| from_points(size)));
        },
    );
}

fn solid<S: FormatLook>(editor: &S::Editor) -> Option<Shape3D> {
    Some(S::look(editor)?.shape.as_deref().cloned().unwrap_or_default())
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

pub fn add_bevel<S: FormatLook>(form: &Form<S>) {
    let part = form.section("3-D Format", false, S::can_be_solid);
    let mut kinds = vec!["No bevel".to_owned()];
    kinds.extend(names_of::<BevelKind>());
    let kinds: Vec<&str> = kinds.iter().map(String::as_str).collect();
    type Side = fn(&mut Shape3D) -> &mut Option<Bevel>;
    let sides: [(&str, Side); 2] = [("Top", |solid| &mut solid.top_bevel), ("Bottom", |solid| &mut solid.bottom_bevel)];
    for (text, side) in sides {
        part.choice(
            &format!("{text} bevel"),
            &kinds,
            move |editor| match side(&mut solid::<S>(editor)?) {
                Some(bevel) => index_of(bevel.kind).map(|index| index + 1),
                None => Some(0),
            },
            move |editor, index| {
                S::change_solid(editor, &|solid| {
                    let bevel = side(solid);
                    let kind =
                        index.checked_sub(1).and_then(|index| BevelKind::NAMES.get(index)).map(|(kind, _)| *kind);
                    let size = bevel.as_ref().map_or((76_200, 76_200), |bevel| (bevel.width, bevel.height));
                    *bevel = kind.map(|kind| Bevel { kind, width: size.0, height: size.1 });
                });
            },
        );
        let sized = part.group(move |editor| solid::<S>(editor).is_some_and(|mut solid| side(&mut solid).is_some()));
        type Length = fn(&mut Bevel) -> &mut i64;
        let lengths: [(&str, Length); 2] = [("Width", |bevel| &mut bevel.width), ("Height", |bevel| &mut bevel.height)];
        for (text, length) in lengths {
            sized.number(
                text,
                Number::POINTS,
                move |editor| Some(points(*length(side(&mut solid::<S>(editor)?).as_mut()?))),
                move |editor, value| {
                    S::change_solid(editor, &|solid| {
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
            move |editor| Some(points(*size(&mut solid::<S>(editor)?))),
            move |editor, value| S::change_solid(editor, &|solid| *size(solid) = from_points(value)),
        );
        part.color(
            &format!("{text} color"),
            Some("Automatic"),
            move |editor| {
                let mut solid = solid::<S>(editor)?;
                Some(color(&mut solid).as_ref().map_or(PaletteColor::None, |own| palette_color::<S>(editor, own, None)))
            },
            move |editor, chosen| S::change_solid(editor, &|solid| *color(solid) = chosen.to_drawing()),
        );
    }
    let names = MATERIALS.map(|(_, name)| name);
    part.choice(
        "Material",
        &names,
        |editor| {
            let material = solid::<S>(editor)?.material.unwrap_or_else(|| SmallStr::new("warmMatte"));
            MATERIALS.iter().position(|(name, _)| *name == &*material)
        },
        |editor, index| {
            let name = MATERIALS[index.min(MATERIALS.len() - 1)].0;
            S::change_solid(editor, &|solid| solid.material = Some(SmallStr::new(name)));
        },
    );
    let names = LIGHTS.map(|(_, name)| name);
    part.choice(
        "Lighting",
        &names,
        |editor| {
            let scene = S::look(editor)?.scene.as_deref().cloned().unwrap_or_default();
            LIGHTS.iter().position(|(name, _)| *name == &*scene.light)
        },
        |editor, index| {
            let name = LIGHTS[index.min(LIGHTS.len() - 1)].0;
            S::change_scene(editor, &|scene| scene.light = SmallStr::new(name));
        },
    );
}

pub fn add_rotation<S: FormatLook>(form: &Form<S>) {
    let part = form.section("3-D Rotation", false, S::can_be_solid);
    let names = CAMERAS.map(|(_, name)| name);
    part.choice(
        "Presets",
        &names,
        |editor| match S::look(editor)?.scene.as_deref() {
            Some(scene) if scene.rotation.is_some() => None,
            Some(scene) => CAMERAS.iter().position(|(name, _)| *name == &*scene.camera),
            None => Some(0),
        },
        |editor, index| {
            let name = CAMERAS[index.min(CAMERAS.len() - 1)].0;
            S::change_scene(editor, &|scene| {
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
                let look = S::look(editor)?;
                let mut rotation = look.scene.as_deref().map(Scene3D::seen_rotation).unwrap_or_default();
                Some(degrees(*angle(&mut rotation)))
            },
            move |editor, degrees| {
                S::change_scene(editor, &|scene| {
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
        |editor| Some(degrees(S::look(editor)?.scene.as_deref().and_then(|scene| scene.field_of_view).unwrap_or(0))),
        |editor, angle| S::change_scene(editor, &|scene| scene.field_of_view = Some(from_degrees(angle))),
    );
}
