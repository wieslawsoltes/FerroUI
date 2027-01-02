//! `ShadowFormat`, `GlowFormat`, `SoftEdgeFormat` and `ReflectionFormat`

use super::color::{set_transparency, transparency_of};
use super::fill::part_of_one;
use super::{emu, points, seen, state, ColorFormat, DrawnObject};
use ferroui_drawingml::color::DrawingColor;
use ferroui_drawingml::effect::{Effects, OuterShadow, Reflection};
use ferroui_drawingml::picture::Alignment;
use ferroui_visualbasic_runtime::{Call, Fault, HostObject, Library, Object, Outcome, Value};
use std::rc::Rc;
use std::sync::Arc;

pub struct ShadowFormat(pub Rc<dyn DrawnObject>);

impl HostObject for ShadowFormat {
    fn class(&self) -> (&'static str, &'static str) {
        (self.0.library(), "ShadowFormat")
    }
}

pub struct GlowFormat(pub Rc<dyn DrawnObject>);

impl HostObject for GlowFormat {
    fn class(&self) -> (&'static str, &'static str) {
        ("Office", "GlowFormat")
    }
}

pub struct SoftEdgeFormat(pub Rc<dyn DrawnObject>);

impl HostObject for SoftEdgeFormat {
    fn class(&self) -> (&'static str, &'static str) {
        ("Office", "SoftEdgeFormat")
    }
}

pub struct ReflectionFormat(pub Rc<dyn DrawnObject>);

impl HostObject for ReflectionFormat {
    fn class(&self) -> (&'static str, &'static str) {
        ("Office", "ReflectionFormat")
    }
}

/// The radii of the soft edges that the gallery offers, in points.
const SOFT_EDGES: [f64; 6] = [1.0, 2.5, 5.0, 10.0, 25.0, 50.0];

fn effects(object: &dyn DrawnObject) -> Outcome<Effects> {
    Ok(seen(object)?.effects.map(|effects| effects.value.as_ref().clone()).unwrap_or_default())
}

fn change(object: &dyn DrawnObject, change: impl FnOnce(&mut Effects)) -> Outcome<()> {
    let mut own = effects(object)?;
    change(&mut own);
    let own = Arc::new(own);
    object.change(&mut |properties| properties.effects = Some(own.clone()))
}

/// The shadow that a shape gets when nothing else is said.
fn usual_shadow() -> OuterShadow {
    let mut color = DrawingColor::rgb(0);
    set_transparency(&mut color, 0.6);
    OuterShadow::new(color, emu(4.0), emu(3.0), 45 * 60_000)
}

impl ShadowFormat {
    fn shadow(&self) -> Outcome<Option<OuterShadow>> {
        Ok(effects(&*self.0)?.shadow())
    }

    fn change(&self, edit: impl FnOnce(&mut OuterShadow)) -> Outcome<()> {
        change(&*self.0, |own| {
            let mut shadow = own.shadow().unwrap_or_else(usual_shadow);
            edit(&mut shadow);
            (own.outer_shadow, own.preset_shadow) = (Some(Box::new(shadow)), None);
        })
    }

    /// How far the shadow is to the right and down, in points.
    fn offset(&self) -> Outcome<(f64, f64)> {
        Ok(self.shadow()?.map_or((0.0, 0.0), |shadow| {
            let (distance, angle) =
                (shadow.distance as f64 / super::EMU_PER_POINT, (f64::from(shadow.direction) / 60_000.0).to_radians());
            (distance * angle.cos(), distance * angle.sin())
        }))
    }

    fn set_offset(&self, (x, y): (f64, f64)) -> Outcome<()> {
        self.change(|shadow| {
            shadow.distance = emu(x.hypot(y));
            shadow.direction = (y.atan2(x).to_degrees().rem_euclid(360.0) * 60_000.0).round() as i32;
        })
    }
}

/// A distance that an argument gives in points.
fn length(call: &mut Call<'_>) -> Outcome<i64> {
    let value = call.number(0)?;
    let fits = (0.0..=4_000.0).contains(&value);
    fits.then(|| emu(value)).ok_or_else(|| Fault::application("The specified value is out of range."))
}

pub(super) fn add_shadow(library: &mut Library) {
    library.class::<ShadowFormat>("ShadowFormat", |class| {
        super::common(class, |this| &this.0);
        class
            .get("Visible As Long", |_, this| Ok(state(this.shadow()?.is_some())))
            .set("Visible(Value As Long)", |call, this| {
                let is_shown = call.flag(0)?;
                match (is_shown, this.shadow()?.is_some()) {
                    (true, false) => this.change(|_| {}),
                    (false, true) => change(&*this.0, |own| (own.outer_shadow, own.preset_shadow) = (None, None)),
                    _ => Ok(()),
                }
            })
            .get("ForeColor As ColorFormat", |_, this| {
                let read = |object: &dyn DrawnObject| Ok(effects(object)?.shadow().map(|shadow| shadow.color));
                let write = |object: &dyn DrawnObject, color: DrawingColor| {
                    change(object, |own| {
                        let mut shadow = own.shadow().unwrap_or_else(usual_shadow);
                        shadow.color = color;
                        (own.outer_shadow, own.preset_shadow) = (Some(Box::new(shadow)), None);
                    })
                };
                Ok(Object::new(ColorFormat::new(&this.0, read, write)).into())
            })
            .get("Transparency As Single", |_, this| {
                Ok(Value::Single(this.shadow()?.map_or(0.0, |shadow| transparency_of(&shadow.color)) as f32))
            })
            .set("Transparency(Value As Single)", |call, this| {
                let value = part_of_one(call, 0)?;
                this.change(|shadow| set_transparency(&mut shadow.color, value))
            })
            .get("Blur As Single", |_, this| Ok(points(this.shadow()?.map_or(0, |shadow| shadow.blur))))
            .set("Blur(Value As Single)", |call, this| {
                let blur = length(call)?;
                this.change(|shadow| shadow.blur = blur)
            })
            .get("OffsetX As Single", |_, this| Ok(Value::Single(this.offset()?.0 as f32)))
            .set("OffsetX(Value As Single)", |call, this| {
                let y = this.offset()?.1;
                this.set_offset((call.number(0)?, y))
            })
            .get("OffsetY As Single", |_, this| Ok(Value::Single(this.offset()?.1 as f32)))
            .set("OffsetY(Value As Single)", |call, this| {
                let x = this.offset()?.0;
                this.set_offset((x, call.number(0)?))
            })
            .method("IncrementOffsetX(Increment As Single)", |call, this| {
                let (x, y) = this.offset()?;
                this.set_offset((x + call.number(0)?, y))
            })
            .method("IncrementOffsetY(Increment As Single)", |call, this| {
                let (x, y) = this.offset()?;
                this.set_offset((x, y + call.number(0)?))
            })
            .get("Size As Single", |_, this| {
                Ok(Value::Single(this.shadow()?.map_or(100.0, |shadow| f64::from(shadow.scale.0) / 1_000.0) as f32))
            })
            .set("Size(Value As Single)", |call, this| {
                let size = (call.number(0)?.clamp(0.0, 200.0) * 1_000.0).round() as i32;
                this.change(|shadow| shadow.scale = (size, size))
            })
            .get("RotateWithShape As Long", |_, this| Ok(state(this.shadow()?.is_some_and(|shadow| shadow.rotates_with_shape))))
            .set("RotateWithShape(Value As Long)", |call, this| {
                let rotates = call.flag(0)?;
                this.change(|shadow| shadow.rotates_with_shape = rotates)
            })
            .get("Type As Long", |_, this| Ok(Value::Long(if this.shadow()?.is_some() { 21 } else { -2 })))
            .set("Type(Value As Long)", |call, this| {
                // The forms of earlier versions are all drawn as the usual one.
                call.long(0)?;
                this.change(|shadow| *shadow = usual_shadow())
            })
            .get("Style As Long", |_, this| Ok(Value::Long(if effects(&*this.0)?.inner_shadow.is_some() { 1 } else { 2 })))
            .get("Obscured As Long", |_, _| Ok(state(false)));
    });
}

pub(super) fn add(library: &mut Library) {
    library.class::<GlowFormat>("GlowFormat", |class| {
        super::common(class, |this| &this.0);
        fn usual() -> Box<(DrawingColor, i64)> {
            Box::new((DrawingColor::rgb(0xFF_FF00), 0))
        }
        class
            .get("Radius As Single", |_, this| Ok(points(effects(&*this.0)?.glow.map_or(0, |glow| glow.1))))
            .set("Radius(Value As Single)", |call, this| {
                let radius = length(call)?;
                change(&*this.0, |own| match radius {
                    0 => own.glow = None,
                    _ => own.glow.get_or_insert_with(usual).1 = radius,
                })
            })
            .get("Color As ColorFormat", |_, this| {
                let read = |object: &dyn DrawnObject| Ok(effects(object)?.glow.map(|glow| glow.0));
                let write = |object: &dyn DrawnObject, color: DrawingColor| {
                    change(object, |own| own.glow.get_or_insert_with(usual).0 = color)
                };
                Ok(Object::new(ColorFormat::new(&this.0, read, write)).into())
            })
            .get("Transparency As Single", |_, this| {
                Ok(Value::Single(effects(&*this.0)?.glow.map_or(0.0, |glow| transparency_of(&glow.0)) as f32))
            })
            .set("Transparency(Value As Single)", |call, this| {
                let value = part_of_one(call, 0)?;
                change(&*this.0, |own| set_transparency(&mut own.glow.get_or_insert_with(usual).0, value))
            });
    });
    library.class::<SoftEdgeFormat>("SoftEdgeFormat", |class| {
        super::common(class, |this| &this.0);
        class
            .get("Radius As Single", |_, this| Ok(points(effects(&*this.0)?.soft_edge.unwrap_or(0))))
            .set("Radius(Value As Single)", |call, this| {
                let radius = length(call)?;
                change(&*this.0, |own| own.soft_edge = (radius > 0).then_some(radius))
            })
            .get("Type As Long", |_, this| {
                let radius = effects(&*this.0)?.soft_edge;
                let at = radius.map(|radius| SOFT_EDGES.iter().position(|known| emu(*known) == radius));
                Ok(Value::Long(match at {
                    None => 0,
                    Some(Some(at)) => at as i32 + 1,
                    Some(None) => -2,
                }))
            })
            .set("Type(Value As Long)", |call, this| {
                let radius = match call.long(0)? {
                    0 => None,
                    number => {
                        let at = usize::try_from(number - 1).map_err(|_| Fault::argument())?;
                        Some(emu(*SOFT_EDGES.get(at).ok_or_else(Fault::argument)?))
                    }
                };
                change(&*this.0, |own| own.soft_edge = radius)
            });
    });
    add_reflection(library);
}

/// The reflections of `MsoReflectionType`: three heights, each touching, 4 and 8 points away.
fn reflection(number: i32) -> Reflection {
    let (row, column) = ((number - 1) / 3, (number - 1) % 3);
    let (opacity, height) = [(52_000, 35_000), (50_000, 55_000), (50_000, 90_000)][column.clamp(0, 2) as usize];
    Reflection {
        blur: 6_350,
        start: (opacity, 0),
        end: (300, height),
        distance: [0, 50_800, 101_600][row.clamp(0, 2) as usize],
        direction: 90 * 60_000,
        fade_direction: 90 * 60_000,
        scale: (100_000, -100_000),
        skew: (0, 0),
        alignment: Alignment::BottomLeft,
        rotates_with_shape: false,
    }
}

fn add_reflection(library: &mut Library) {
    library.class::<ReflectionFormat>("ReflectionFormat", |class| {
        fn change_own(this: &ReflectionFormat, edit: impl FnOnce(&mut Reflection)) -> Outcome<()> {
            change(&*this.0, |own| edit(own.reflection.get_or_insert_with(|| Box::new(reflection(1)))))
        }
        super::common(class, |this| &this.0);
        class
            .get("Type As Long", |_, this| {
                let own = effects(&*this.0)?.reflection;
                Ok(Value::Long(own.map_or(0, |own| (1..=9).find(|number| reflection(*number) == *own).unwrap_or(-2))))
            })
            .set("Type(Value As Long)", |call, this| {
                let number = call.long(0)?;
                if !(0..=9).contains(&number) {
                    return Err(Fault::argument());
                }
                change(&*this.0, |own| own.reflection = (number > 0).then(|| Box::new(reflection(number))))
            })
            .get("Blur As Single", |_, this| Ok(points(effects(&*this.0)?.reflection.map_or(0, |own| own.blur))))
            .set("Blur(Value As Single)", |call, this| {
                let blur = length(call)?;
                change_own(this, |own| own.blur = blur)
            })
            .get("Offset As Single", |_, this| Ok(points(effects(&*this.0)?.reflection.map_or(0, |own| own.distance))))
            .set("Offset(Value As Single)", |call, this| {
                let distance = length(call)?;
                change_own(this, |own| own.distance = distance)
            })
            .get("Size As Single", |_, this| {
                Ok(Value::Single(effects(&*this.0)?.reflection.map_or(0.0, |own| own.end.1 as f32 / 1_000.0)))
            })
            .set("Size(Value As Single)", |call, this| {
                let size = (call.number(0)?.clamp(0.0, 100.0) * 1_000.0).round() as i32;
                change_own(this, |own| own.end.1 = size)
            })
            .get("Transparency As Single", |_, this| {
                let own = effects(&*this.0)?.reflection;
                Ok(Value::Single(own.map_or(0.0, |own| 1.0 - own.start.0 as f32 / 100_000.0)))
            })
            .set("Transparency(Value As Single)", |call, this| {
                let opacity = ((1.0 - part_of_one(call, 0)?) * 100_000.0).round() as i32;
                change_own(this, |own| own.start.0 = opacity)
            });
    });
}
