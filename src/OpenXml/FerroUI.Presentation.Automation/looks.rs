//! Backgrounds, the tones of shapes in gray, and `ThreeDFormat`

use crate::place::SheetPlace;
use crate::shapes::{Shape, ShapeOf};
use crate::{common, host_object, range, Member, PowerPoint, EMU_PER_POINT, MIXED};
use ferroui_drawingml::color::DrawingColor;
use ferroui_drawingml::properties::{BlackWhiteMode, ShapeProperties};
use ferroui_drawingml::three_d::{Bevel, BevelKind, Rotation3D, Scene3D, Shape3D};
use ferroui_visualbasic_host::drawing::{ColorFormat, DrawnObject};
use ferroui_visualbasic_runtime::{CallKind, ClassBuilder, Fault, Library, Object, Outcome, Value};
use std::rc::Rc;
use std::sync::Arc;

/// The background of a sheet, which macros see as shapes.
pub(crate) fn background(place: &SheetPlace) -> Object {
    range::of_shapes(place, vec![ShapeOf::Background])
}

/// The numbers of `MsoBlackWhiteMode`, where 1 is what shapes have that say nothing.
const TONES: [(i32, BlackWhiteMode); 9] = [
    (1, BlackWhiteMode::Automatic),
    (2, BlackWhiteMode::Gray),
    (3, BlackWhiteMode::LightGray),
    (4, BlackWhiteMode::InverseGray),
    (5, BlackWhiteMode::GrayWhite),
    (6, BlackWhiteMode::BlackGray),
    (7, BlackWhiteMode::BlackWhite),
    (8, BlackWhiteMode::Black),
    (9, BlackWhiteMode::White),
];

pub(crate) fn tones(shape: &Shape) -> Outcome<i32> {
    let own = shape.get()?.properties.black_white;
    Ok(match own {
        None => 1,
        Some(BlackWhiteMode::Hidden) => 10,
        Some(own) => TONES.iter().find(|tone| tone.1 == own).map_or(MIXED, |tone| tone.0),
    })
}

pub(crate) fn set_tones(shape: &Shape, mode: i32) -> Outcome<()> {
    let own = match mode {
        10 => BlackWhiteMode::Hidden,
        mode => TONES.iter().find(|tone| tone.0 == mode).ok_or_else(Fault::argument)?.1,
    };
    shape.change_shape(|shape| shape.properties_mut().black_white = Some(own))
}

/// `ThreeDFormat`
struct ThreeDFormat(Shape);
host_object!(ThreeDFormat, "ThreeDFormat");

impl Member for ThreeDFormat {
    fn app(&self) -> &PowerPoint {
        self.0.app()
    }

    fn parent(&self) -> Object {
        Object::new(self.0.clone())
    }
}

pub(crate) fn three_d(shape: &Shape) -> Object {
    Object::new(ThreeDFormat(shape.clone()))
}

/// The names of `ST_BevelPresetType` in the order of `MsoBevelType` from 2 on.
const BEVELS: [BevelKind; 12] = [
    BevelKind::RelaxedInset,
    BevelKind::Circle,
    BevelKind::Slope,
    BevelKind::Cross,
    BevelKind::Angle,
    BevelKind::SoftRound,
    BevelKind::Convex,
    BevelKind::CoolSlant,
    BevelKind::Divot,
    BevelKind::Riblet,
    BevelKind::HardEdge,
    BevelKind::ArtDeco,
];

/// The names of `ST_LightRigType` in the order of `MsoLightRigType` from 1 on.
const LIGHTS: [&str; 27] = [
    "legacyFlat1",
    "legacyFlat2",
    "legacyFlat3",
    "legacyFlat4",
    "legacyNormal1",
    "legacyNormal2",
    "legacyNormal3",
    "legacyNormal4",
    "legacyHarsh1",
    "legacyHarsh2",
    "legacyHarsh3",
    "legacyHarsh4",
    "threePt",
    "balanced",
    "soft",
    "harsh",
    "flood",
    "contrasting",
    "morning",
    "sunrise",
    "sunset",
    "chilly",
    "freezing",
    "flat",
    "twoPt",
    "glow",
    "brightRoom",
];

/// The names of `ST_PresetMaterialType` in the order of `MsoPresetMaterial` from 1 on.
const MATERIALS: [&str; 15] = [
    "legacyMatte",
    "legacyPlastic",
    "legacyMetal",
    "legacyWireframe",
    "matte",
    "plastic",
    "metal",
    "warmMatte",
    "translucentPowder",
    "powder",
    "dkEdge",
    "softEdge",
    "clear",
    "flat",
    "softmetal",
];

/// The names of `ST_PresetCameraType` in the order of `MsoPresetCamera` from 1 on.
const CAMERAS: [&str; 62] = [
    "legacyObliqueTopLeft",
    "legacyObliqueTop",
    "legacyObliqueTopRight",
    "legacyObliqueLeft",
    "legacyObliqueFront",
    "legacyObliqueRight",
    "legacyObliqueBottomLeft",
    "legacyObliqueBottom",
    "legacyObliqueBottomRight",
    "legacyPerspectiveTopLeft",
    "legacyPerspectiveTop",
    "legacyPerspectiveTopRight",
    "legacyPerspectiveLeft",
    "legacyPerspectiveFront",
    "legacyPerspectiveRight",
    "legacyPerspectiveBottomLeft",
    "legacyPerspectiveBottom",
    "legacyPerspectiveBottomRight",
    "orthographicFront",
    "isometricTopUp",
    "isometricTopDown",
    "isometricBottomUp",
    "isometricBottomDown",
    "isometricLeftUp",
    "isometricLeftDown",
    "isometricRightUp",
    "isometricRightDown",
    "isometricOffAxis1Left",
    "isometricOffAxis1Right",
    "isometricOffAxis1Top",
    "isometricOffAxis2Left",
    "isometricOffAxis2Right",
    "isometricOffAxis2Top",
    "isometricOffAxis3Left",
    "isometricOffAxis3Right",
    "isometricOffAxis3Bottom",
    "isometricOffAxis4Left",
    "isometricOffAxis4Right",
    "isometricOffAxis4Bottom",
    "obliqueTopLeft",
    "obliqueTop",
    "obliqueTopRight",
    "obliqueLeft",
    "obliqueRight",
    "obliqueBottomLeft",
    "obliqueBottom",
    "obliqueBottomRight",
    "perspectiveFront",
    "perspectiveLeft",
    "perspectiveRight",
    "perspectiveAbove",
    "perspectiveBelow",
    "perspectiveAboveLeftFacing",
    "perspectiveAboveRightFacing",
    "perspectiveContrastingLeftFacing",
    "perspectiveContrastingRightFacing",
    "perspectiveHeroicLeftFacing",
    "perspectiveHeroicRightFacing",
    "perspectiveHeroicExtremeLeftFacing",
    "perspectiveHeroicExtremeRightFacing",
    "perspectiveRelaxed",
    "perspectiveRelaxedModerately",
];

/// The names of `ST_LightRigDirection` in the order of `MsoPresetLightingDirection`; 5 is none.
const DIRECTIONS: [&str; 9] = ["tl", "t", "tr", "l", "", "r", "bl", "b", "br"];

fn number_in(names: &[&str], name: &str) -> i32 {
    names.iter().position(|known| *known == name).map_or(MIXED, |at| at as i32 + 1)
}

fn name_in(names: &[&'static str], number: i32) -> Outcome<&'static str> {
    let name = usize::try_from(number - 1).ok().and_then(|at| names.get(at)).filter(|name| !name.is_empty());
    name.copied().ok_or_else(Fault::argument)
}

fn points(emu: i64) -> Value {
    crate::points(emu)
}

/// An angle that a macro has, in degrees from -180 to 180.
fn degrees(units: i32) -> f64 {
    let angle = (f64::from(units) / 60_000.0).rem_euclid(360.0);
    if angle > 180.0 {
        angle - 360.0
    } else {
        angle
    }
}

fn units(degrees: f64) -> i32 {
    (degrees.rem_euclid(360.0) * 60_000.0).round() as i32 % 21_600_000
}

/// One of the three ways in which a shape is turned.
#[derive(Clone, Copy)]
enum Turn {
    X,
    Y,
    Z,
}

impl ThreeDFormat {
    fn scene(&self) -> Outcome<Scene3D> {
        Ok(self.0.properties()?.0.scene.map(|own| Scene3D::clone(&own)).unwrap_or_default())
    }

    fn solid(&self) -> Outcome<Shape3D> {
        Ok(self.0.properties()?.0.shape.map(|own| Shape3D::clone(&own)).unwrap_or_default())
    }

    fn change_both(&self, change: impl Fn(&mut Scene3D, &mut Shape3D)) -> Outcome<()> {
        DrawnObject::change(&self.0, &mut |own: &mut ShapeProperties| {
            let mut scene = own.scene.as_deref().cloned().unwrap_or_default();
            let mut solid = own.shape.as_deref().cloned().unwrap_or_default();
            change(&mut scene, &mut solid);
            (own.scene, own.shape) = (Some(Arc::new(scene)), Some(Arc::new(solid)));
        })
    }

    fn change_scene(&self, change: impl Fn(&mut Scene3D)) -> Outcome<()> {
        self.change_both(|scene, _| change(scene))
    }

    fn change_solid(&self, change: impl Fn(&mut Shape3D)) -> Outcome<()> {
        self.change_both(|_, solid| change(solid))
    }

    fn turn(&self, turn: Turn) -> Outcome<f64> {
        let scene = self.scene()?;
        let own = scene.seen_rotation();
        Ok(degrees(match turn {
            Turn::X => own.longitude,
            Turn::Y => own.latitude,
            Turn::Z => own.revolution,
        }))
    }

    fn set_turn(&self, turn: Turn, value: f64) -> Outcome<()> {
        self.change_scene(|scene| {
            let mut own = scene.seen_rotation();
            match turn {
                Turn::X => own.longitude = units(value),
                Turn::Y => own.latitude = units(value),
                Turn::Z => own.revolution = units(value),
            }
            scene.rotation = Some(own);
        })
    }

    fn color(&self, is_contour: bool) -> Object {
        let write = self.0.clone();
        let of = move |own: &Shape3D| if is_contour { own.contour_color.clone() } else { own.depth_color.clone() };
        Object::new(ColorFormat::new(
            &(Rc::new(self.0.clone()) as Rc<dyn DrawnObject>),
            move |read: &dyn DrawnObject| Ok(read.properties()?.0.shape.and_then(|own| of(&own))),
            move |_: &dyn DrawnObject, color: DrawingColor| {
                ThreeDFormat(write.clone()).change_solid(|own| {
                    let slot = if is_contour { &mut own.contour_color } else { &mut own.depth_color };
                    *slot = Some(color.clone());
                })
            },
        ))
    }
}

fn bevel_of(solid: &Shape3D, is_top: bool) -> Option<Bevel> {
    if is_top {
        solid.top_bevel
    } else {
        solid.bottom_bevel
    }
}

fn add_bevels(class: &mut ClassBuilder<'_, ThreeDFormat>) {
    for (name, is_top) in [("BevelTop", true), ("BevelBottom", false)] {
        class.member(CallKind::Get, format!("{name}Type As MsoBevelType"), move |call| {
            let own = bevel_of(&crate::this::<ThreeDFormat>(call)?.solid()?, is_top);
            let at = own.and_then(|own| BEVELS.iter().position(|kind| *kind == own.kind));
            Ok(Value::Long(at.map_or(1, |at| at as i32 + 2)))
        });
        class.member(CallKind::Let, format!("{name}Type(Value As MsoBevelType)"), move |call| {
            let number = call.long(0)?;
            let kind = match number {
                1 => None,
                number => {
                    Some(*usize::try_from(number - 2).ok().and_then(|at| BEVELS.get(at)).ok_or_else(Fault::argument)?)
                }
            };
            crate::this::<ThreeDFormat>(call)?.change_solid(|own| {
                let slot = if is_top { &mut own.top_bevel } else { &mut own.bottom_bevel };
                let (width, height) = slot.map_or((76_200, 76_200), |own| (own.width, own.height));
                *slot = kind.map(|kind| Bevel { kind, width, height });
            })?;
            Ok(Value::Empty)
        });
        for (part, is_width) in [("Inset", true), ("Depth", false)] {
            class.member(CallKind::Get, format!("{name}{part} As Single"), move |call| {
                let own = bevel_of(&crate::this::<ThreeDFormat>(call)?.solid()?, is_top);
                Ok(points(own.map_or(0, |own| if is_width { own.width } else { own.height })))
            });
            class.member(CallKind::Let, format!("{name}{part}(Value As Single)"), move |call| {
                let size = crate::emu(call.number(0)?.max(0.0));
                crate::this::<ThreeDFormat>(call)?.change_solid(|own| {
                    let slot = if is_top { &mut own.top_bevel } else { &mut own.bottom_bevel };
                    let mut bevel = slot.unwrap_or(Bevel { kind: BevelKind::Circle, width: 76_200, height: 76_200 });
                    *(if is_width { &mut bevel.width } else { &mut bevel.height }) = size;
                    *slot = Some(bevel);
                })?;
                Ok(Value::Empty)
            });
        }
    }
}

fn add_turns(class: &mut ClassBuilder<'_, ThreeDFormat>) {
    for (name, turn) in [("X", Turn::X), ("Y", Turn::Y), ("Z", Turn::Z)] {
        class.member(CallKind::Get, format!("Rotation{name} As Single"), move |call| {
            Ok(Value::Single(crate::this::<ThreeDFormat>(call)?.turn(turn)? as f32))
        });
        class.member(CallKind::Let, format!("Rotation{name}(Value As Single)"), move |call| {
            let value = call.number(0)?;
            crate::this::<ThreeDFormat>(call)?.set_turn(turn, value).map(|()| Value::Empty)
        });
    }
    let turns = [
        ("RotationX", Turn::X),
        ("RotationY", Turn::Y),
        ("RotationZ", Turn::Z),
        ("RotationHorizontal", Turn::X),
        ("RotationVertical", Turn::Y),
    ];
    for (name, turn) in turns {
        class.member(CallKind::Method, format!("Increment{name}(Increment As Single)"), move |call| {
            let by = call.number(0)?;
            let own = crate::this::<ThreeDFormat>(call)?;
            own.set_turn(turn, own.turn(turn)? + by).map(|()| Value::Empty)
        });
    }
    class.method("ResetRotation", |_, this| {
        this.change_scene(|scene| {
            scene.rotation = None;
            if !scene.camera.starts_with("perspective") {
                scene.camera = "orthographicFront".into();
            }
        })
    });
}

fn add_scene(class: &mut ClassBuilder<'_, ThreeDFormat>) {
    class
        .get("PresetCamera As MsoPresetCamera", |_, this| Ok(Value::Long(number_in(&CAMERAS, &this.scene()?.camera))))
        .method("SetPresetCamera(PresetCamera As MsoPresetCamera)", |call, this| {
            let name = name_in(&CAMERAS, call.long(0)?)?;
            this.change_scene(|scene| {
                scene.camera = name.into();
                (scene.rotation, scene.field_of_view) = (None, None);
            })
        })
        .get("FieldOfView As Single", |_, this| {
            Ok(Value::Single((f64::from(this.scene()?.field_of_view.unwrap_or(0)) / 60_000.0) as f32))
        })
        .set("FieldOfView(Value As Single)", |call, this| {
            let angle = call.number(0)?;
            let angle = Some(angle).filter(|angle| (0.0..180.0).contains(angle)).ok_or_else(Fault::argument)?;
            this.change_scene(|scene| scene.field_of_view = Some(units(angle)))
        })
        .get("Perspective As MsoTriState", |_, this| Ok(crate::state(this.scene()?.camera.contains("erspective"))))
        .set("Perspective(Value As MsoTriState)", |call, this| {
            let camera = if call.flag(0)? { "perspectiveFront" } else { "orthographicFront" };
            this.change_scene(|scene| scene.camera = camera.into())
        })
        .get("PresetLighting As MsoLightRigType", |_, this| Ok(Value::Long(number_in(&LIGHTS, &this.scene()?.light))))
        .set("PresetLighting(Value As MsoLightRigType)", |call, this| {
            let name = name_in(&LIGHTS, call.long(0)?)?;
            this.change_scene(|scene| scene.light = name.into())
        })
        .get("PresetLightingDirection As MsoPresetLightingDirection", |_, this| {
            Ok(Value::Long(number_in(&DIRECTIONS, &this.scene()?.light_direction)))
        })
        .set("PresetLightingDirection(Value As MsoPresetLightingDirection)", |call, this| {
            let name = name_in(&DIRECTIONS, call.long(0)?)?;
            this.change_scene(|scene| scene.light_direction = name.into())
        })
        .get("PresetLightingSoftness As MsoPresetLightingSoftness", |_, _| Ok(Value::Long(2)))
        .get("LightAngle As Single", |_, this| {
            let own = this.scene()?.light_rotation.unwrap_or_default();
            Ok(Value::Single(degrees(own.revolution).rem_euclid(360.0) as f32))
        })
        .set("LightAngle(Value As Single)", |call, this| {
            let angle = units(call.number(0)?);
            this.change_scene(|scene| {
                scene.light_rotation =
                    Some(Rotation3D { revolution: angle, ..scene.light_rotation.unwrap_or_default() });
            })
        });
}

fn add_solid(class: &mut ClassBuilder<'_, ThreeDFormat>) {
    class
        .get("Visible As MsoTriState", |_, this| {
            let solid = this.solid()?;
            Ok(crate::state(solid.depth > 0 || solid.top_bevel.is_some() || solid.bottom_bevel.is_some()))
        })
        .set("Visible(Value As MsoTriState)", |call, this| match call.flag(0)? {
            true => {
                this.change_solid(|own| own.depth = if own.depth > 0 { own.depth } else { 36 * EMU_PER_POINT as i64 })
            }
            false => DrawnObject::change(&this.0, &mut |own| (own.scene, own.shape) = (None, None)),
        })
        .get("Depth As Single", |_, this| Ok(points(this.solid()?.depth)))
        .set("Depth(Value As Single)", |call, this| {
            let depth = crate::emu(call.number(0)?.clamp(0.0, 9_600.0));
            this.change_solid(|own| own.depth = depth)
        })
        .get("Z As Single", |_, this| Ok(points(this.solid()?.elevation)))
        .set("Z(Value As Single)", |call, this| {
            let elevation = crate::emu(call.number(0)?);
            this.change_solid(|own| own.elevation = elevation)
        })
        .get("ContourWidth As Single", |_, this| Ok(points(this.solid()?.contour_width)))
        .set("ContourWidth(Value As Single)", |call, this| {
            let width = crate::emu(call.number(0)?.max(0.0));
            this.change_solid(|own| own.contour_width = width)
        })
        .get("ContourColor As ColorFormat", |_, this| Ok(this.color(true).into()))
        .get("ExtrusionColor As ColorFormat", |_, this| Ok(this.color(false).into()))
        .get("ExtrusionColorType As MsoExtrusionColorType", |_, this| {
            Ok(Value::Long(if this.solid()?.depth_color.is_some() { 2 } else { 1 }))
        })
        .set("ExtrusionColorType(Value As MsoExtrusionColorType)", |call, this| {
            let is_own = call.long(0)? == 2;
            this.change_solid(|own| {
                own.depth_color =
                    is_own.then(|| own.depth_color.clone().unwrap_or_else(|| DrawingColor::rgb(0xFF_FFFF)));
            })
        })
        .get("PresetMaterial As MsoPresetMaterial", |_, this| {
            Ok(Value::Long(number_in(&MATERIALS, this.solid()?.material.as_deref().unwrap_or("warmMatte"))))
        })
        .set("PresetMaterial(Value As MsoPresetMaterial)", |call, this| {
            let name = name_in(&MATERIALS, call.long(0)?)?;
            this.change_solid(|own| own.material = Some(name.into()))
        })
        .get("ProjectText As MsoTriState", |_, _| Ok(crate::state(false)));
}

pub(crate) fn add(library: &mut Library) {
    library.class::<ThreeDFormat>("ThreeDFormat", |class| {
        common(class);
        add_scene(class);
        add_solid(class);
        add_bevels(class);
        add_turns(class);
    });
}
