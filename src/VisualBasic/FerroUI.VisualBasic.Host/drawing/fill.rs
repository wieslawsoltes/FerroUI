//! `FillFormat`, `GradientStops` and `GradientStop`

use super::color::{rgb_of_number, set_transparency, transparency_of};
use super::{emu, fill_of, state, ColorFormat, DrawnObject, EMU_PER_POINT};
use ferroui_drawingml::color::{DrawingColor, TransformKind};
use ferroui_drawingml::fill::{
    Fill, GradientFill, GradientKind, GradientPath, GradientStop, PatternFill, PatternKind, RelativeInsets,
};
use ferroui_drawingml::picture::{Alignment, PictureMode};
use ferroui_visualbasic_runtime::{Call, CallKind, ClassBuilder, Fault, HostObject, Library, Object, Outcome, Value};
use std::rc::Rc;

/// How an area is filled.
pub struct FillFormat(pub Rc<dyn DrawnObject>);

impl HostObject for FillFormat {
    fn class(&self) -> (&'static str, &'static str) {
        (self.0.library(), "FillFormat")
    }
}

struct GradientStops(Rc<dyn DrawnObject>);

impl HostObject for GradientStops {
    fn class(&self) -> (&'static str, &'static str) {
        (self.0.library(), "GradientStops")
    }
}

struct Stop(Rc<dyn DrawnObject>, usize);

impl HostObject for Stop {
    fn class(&self) -> (&'static str, &'static str) {
        (self.0.library(), "GradientStop")
    }
}

/// `MsoPatternType`, without what has no number there.
const PATTERNS: [(PatternKind, i32); 54] = [
    (PatternKind::Percent5, 1),
    (PatternKind::Percent10, 2),
    (PatternKind::Percent20, 3),
    (PatternKind::Percent25, 4),
    (PatternKind::Percent30, 5),
    (PatternKind::Percent40, 6),
    (PatternKind::Percent50, 7),
    (PatternKind::Percent60, 8),
    (PatternKind::Percent70, 9),
    (PatternKind::Percent75, 10),
    (PatternKind::Percent80, 11),
    (PatternKind::Percent90, 12),
    (PatternKind::DarkHorizontal, 13),
    (PatternKind::DarkVertical, 14),
    (PatternKind::DarkDownwardDiagonal, 15),
    (PatternKind::DarkUpwardDiagonal, 16),
    (PatternKind::SmallCheckerboard, 17),
    (PatternKind::Trellis, 18),
    (PatternKind::LightHorizontal, 19),
    (PatternKind::LightVertical, 20),
    (PatternKind::LightDownwardDiagonal, 21),
    (PatternKind::LightUpwardDiagonal, 22),
    (PatternKind::SmallGrid, 23),
    (PatternKind::DottedDiamond, 24),
    (PatternKind::WideDownwardDiagonal, 25),
    (PatternKind::WideUpwardDiagonal, 26),
    (PatternKind::DashedUpwardDiagonal, 27),
    (PatternKind::DashedDownwardDiagonal, 28),
    (PatternKind::NarrowVertical, 29),
    (PatternKind::NarrowHorizontal, 30),
    (PatternKind::DashedVertical, 31),
    (PatternKind::DashedHorizontal, 32),
    (PatternKind::LargeConfetti, 33),
    (PatternKind::LargeGrid, 34),
    (PatternKind::HorizontalBrick, 35),
    (PatternKind::LargeCheckerboard, 36),
    (PatternKind::SmallConfetti, 37),
    (PatternKind::ZigZag, 38),
    (PatternKind::SolidDiamond, 39),
    (PatternKind::DiagonalBrick, 40),
    (PatternKind::OpenDiamond, 41),
    (PatternKind::Plaid, 42),
    (PatternKind::Sphere, 43),
    (PatternKind::Weave, 44),
    (PatternKind::DottedGrid, 45),
    (PatternKind::Divot, 46),
    (PatternKind::Shingle, 47),
    (PatternKind::Wave, 48),
    (PatternKind::Horizontal, 49),
    (PatternKind::Vertical, 50),
    (PatternKind::Cross, 51),
    (PatternKind::DownwardDiagonal, 52),
    (PatternKind::UpwardDiagonal, 53),
    (PatternKind::DiagonalCross, 54),
];

/// The degrees of a gradient of `MsoGradientStyle`; `None` for one from a corner or the middle.
const fn angle_of(style: i32) -> Option<f64> {
    match style {
        1 => Some(90.0),
        2 => Some(0.0),
        3 => Some(315.0),
        4 => Some(45.0),
        _ => None,
    }
}

/// A gradient of two colors in a style of `MsoGradientStyle`, in one of its variants.
fn gradient(style: i32, variant: i32, first: DrawingColor, second: DrawingColor) -> Outcome<Fill> {
    if !(1..=7).contains(&style) || !(1..=4).contains(&variant) {
        return Err(Fault::argument());
    }
    let (near, far) = if variant % 2 == 1 { (first, second) } else { (second, first) };
    let colors = if variant <= 2 { vec![near, far] } else { vec![near.clone(), far, near] };
    let mut made = GradientFill::linear(angle_of(style).unwrap_or(0.0), colors);
    if angle_of(style).is_none() {
        let corner = |right: i32, bottom: i32| RelativeInsets { left: 100_000 - right, top: 100_000 - bottom, right, bottom };
        let fill_to = match (style, variant) {
            (5, 1) => corner(100_000, 100_000),
            (5, 2) => corner(0, 100_000),
            (5, 3) => corner(100_000, 0),
            (5, _) => corner(0, 0),
            _ => corner(50_000, 50_000),
        };
        made.kind = GradientKind::Path { path: GradientPath::Rectangle, fill_to };
    }
    Ok(Fill::Gradient(Box::new(made)))
}

/// The first or the second color of a fill.
fn color_in(fill: &Fill, is_second: bool) -> Option<&DrawingColor> {
    match fill {
        Fill::Solid(color) => (!is_second).then_some(color),
        Fill::Gradient(own) => if is_second { own.stops.last() } else { own.stops.first() }.map(|stop| &stop.color),
        Fill::Pattern(own) => Some(if is_second { &own.background } else { &own.foreground }),
        Fill::None | Fill::Picture(_) | Fill::Group => None,
    }
}

/// Gives a fill its first or its second color. What had none is solid then.
fn set_color(fill: &mut Fill, is_second: bool, color: DrawingColor) {
    match fill {
        Fill::Gradient(own) => {
            if let Some(stop) = if is_second { own.stops.last_mut() } else { own.stops.first_mut() } {
                stop.color = color;
            }
        }
        Fill::Pattern(own) if is_second => own.background = color,
        Fill::Pattern(own) => own.foreground = color,
        // A solid fill keeps no second color.
        _ if is_second => {}
        _ => *fill = Fill::Solid(color),
    }
}

impl FillFormat {
    fn change(&self, change: impl FnOnce(&mut Fill)) -> Outcome<()> {
        let mut fill = fill_of(&*self.0)?;
        change(&mut fill);
        set_fill(&*self.0, &fill)
    }

    fn colors(&self) -> Outcome<(DrawingColor, DrawingColor)> {
        let fill = fill_of(&*self.0)?;
        let color = |is_second| color_in(&fill, is_second).cloned();
        Ok((
            color(false).unwrap_or_else(|| DrawingColor::rgb(0xFF_FFFF)),
            color(true).unwrap_or_else(|| DrawingColor::rgb(0xFF_FFFF)),
        ))
    }

    fn color(&self, is_second: bool) -> Value {
        let read = move |object: &dyn DrawnObject| Ok(color_in(&fill_of(object)?, is_second).cloned());
        let write = move |object: &dyn DrawnObject, color: DrawingColor| {
            let mut fill = fill_of(object)?;
            set_color(&mut fill, is_second, color);
            set_fill(object, &fill)
        };
        Object::new(ColorFormat::new(&self.0, read, write)).into()
    }
}

fn set_fill(object: &dyn DrawnObject, fill: &Fill) -> Outcome<()> {
    object.change(&mut |own| own.fill = Some(fill.clone()))
}

fn stops_of(object: &dyn DrawnObject) -> Outcome<GradientFill> {
    match fill_of(object)? {
        Fill::Gradient(own) => Ok(*own),
        _ => Err(Fault::application("This member can only be accessed for a fill with a gradient.")),
    }
}

fn set_stops(object: &dyn DrawnObject, change: impl FnOnce(&mut GradientFill)) -> Outcome<()> {
    let mut own = stops_of(object)?;
    change(&mut own);
    set_fill(object, &Fill::Gradient(Box::new(own)))
}

pub(super) fn part_of_one(call: &mut Call<'_>, at: usize) -> Outcome<f64> {
    let value = call.number(at)?;
    let fits = (0.0..=1.0).contains(&value);
    fits.then_some(value).ok_or_else(|| Fault::application("The specified value is out of range."))
}

pub(super) fn add(library: &mut Library) {
    library.class::<FillFormat>("FillFormat", |class| {
        super::common(class, |this| &this.0);
        class
            .get("Visible As Long", |_, this| Ok(state(fill_of(&*this.0)? != Fill::None)))
            .set("Visible(Value As Long)", |call, this| {
                let is_shown = call.flag(0)?;
                let is_empty = fill_of(&*this.0)? == Fill::None;
                match (is_shown, is_empty) {
                    (false, false) => set_fill(&*this.0, &Fill::None),
                    (true, true) => set_fill(&*this.0, &Fill::Solid(DrawingColor::rgb(0xFF_FFFF))),
                    _ => Ok(()),
                }
            })
            .get("ForeColor As ColorFormat", |_, this| Ok(this.color(false)))
            .set_object("ForeColor(Value)", |call, this| color_from(call, this, false))
            .get("BackColor As ColorFormat", |_, this| Ok(this.color(true)))
            .set_object("BackColor(Value)", |call, this| color_from(call, this, true))
            .get("Transparency As Single", |_, this| {
                Ok(Value::Single(color_in(&fill_of(&*this.0)?, false).map_or(0.0, transparency_of) as f32))
            })
            .set("Transparency(Value As Single)", |call, this| {
                let value = part_of_one(call, 0)?;
                this.change(|fill| match fill {
                    Fill::Solid(color) => set_transparency(color, value),
                    Fill::Gradient(own) => own.stops.iter_mut().for_each(|stop| set_transparency(&mut stop.color, value)),
                    Fill::Pattern(own) => {
                        set_transparency(&mut own.foreground, value);
                        set_transparency(&mut own.background, value);
                    }
                    Fill::None | Fill::Picture(_) | Fill::Group => {}
                })
            })
            .get("Type As Long", |_, this| {
                Ok(Value::Long(match fill_of(&*this.0)? {
                    Fill::None | Fill::Solid(_) => 1,
                    Fill::Pattern(_) => 2,
                    Fill::Gradient(_) => 3,
                    Fill::Picture(_) => 6,
                    Fill::Group => 5,
                }))
            })
            .method("Solid", |_, this| {
                let (color, _) = this.colors()?;
                set_fill(&*this.0, &Fill::Solid(color))
            })
            .method("TwoColorGradient(Style As Long, Variant As Long)", |call, this| {
                let (first, second) = this.colors()?;
                set_fill(&*this.0, &gradient(call.long(0)?, call.long(1)?, first, second)?)
            })
            .method("OneColorGradient(Style As Long, Variant As Long, Degree As Single)", |call, this| {
                let (first, _) = this.colors()?;
                // From black (0) over the color itself to white (1).
                let degree = part_of_one(call, 2)?;
                let part = |value: f64| (value * 100_000.0).round() as i32;
                let second = first.clone().with(TransformKind::LuminanceModulation, part(1.0 - (degree * 2.0 - 1.0).abs()));
                let second = match degree > 0.5 {
                    true => second.with(TransformKind::LuminanceOffset, part(degree * 2.0 - 1.0)),
                    false => second,
                };
                set_fill(&*this.0, &gradient(call.long(0)?, call.long(1)?, first, second)?)
            })
            .method("Patterned(Pattern As Long)", |call, this| {
                let number = call.long(0)?;
                let kind = PATTERNS.iter().find(|known| known.1 == number).ok_or_else(Fault::argument)?.0;
                let (foreground, background) = this.colors()?;
                set_fill(&*this.0, &Fill::Pattern(Box::new(PatternFill { kind, foreground, background })))
            })
            .get("Pattern As Long", |_, this| {
                Ok(Value::Long(match fill_of(&*this.0)? {
                    Fill::Pattern(own) => PATTERNS.iter().find(|known| known.0 == own.kind).map_or(-2, |known| known.1),
                    _ => -2,
                }))
            })
            .get("GradientAngle As Single", |_, this| match stops_of(&*this.0)?.kind {
                GradientKind::Linear { angle, .. } => Ok(Value::Single(((360.0 - f64::from(angle) / 60_000.0) % 360.0) as f32)),
                GradientKind::Path { .. } => Err(Fault::application("The specified value is out of range.")),
            })
            .set("GradientAngle(Value As Single)", |call, this| {
                let degrees = call.number(0)?;
                let angle = ((360.0 - degrees).rem_euclid(360.0) * 60_000.0).round() as i32;
                set_stops(&*this.0, |own| own.kind = GradientKind::Linear { angle, is_scaled: false })
            })
            .get("GradientStyle As Long", |_, this| {
                Ok(Value::Long(match stops_of(&*this.0)?.kind {
                    GradientKind::Linear { angle, .. } => match angle / 60_000 {
                        90 | 270 => 1,
                        0 | 180 => 2,
                        315 | 135 => 3,
                        45 | 225 => 4,
                        _ => -2,
                    },
                    GradientKind::Path { fill_to, .. } if fill_to.left == 50_000 => 7,
                    GradientKind::Path { .. } => 5,
                }))
            })
            .get("GradientColorType As Long", |_, this| Ok(Value::Long(if stops_of(&*this.0)?.stops.len() > 2 { 4 } else { 2 })))
            .get("GradientStops As GradientStops", |_, this| {
                stops_of(&*this.0)?;
                Ok(Object::new(GradientStops(this.0.clone())).into())
            })
            .get("RotateWithObject As Long", |_, this| {
                Ok(state(match fill_of(&*this.0)? {
                    Fill::Gradient(own) => own.rotates_with_shape.unwrap_or(true),
                    _ => true,
                }))
            })
            .set("RotateWithObject(Value As Long)", |call, this| {
                let rotates = call.flag(0)?;
                this.change(|fill| {
                    if let Fill::Gradient(own) = fill {
                        own.rotates_with_shape = Some(rotates);
                    }
                })
            })
            .method("UserPicture(PictureFile As String)", |call, this| {
                let path = call.string(0)?;
                let data = read_file(call, &path)?;
                let content_type = image_type(&data).ok_or_else(|| Fault::application("The specified file wasn't found."))?;
                this.0.fill_with_picture(&data, content_type)
            })
            .method("UserTextured(TextureFile As String)", |call, this| {
                let path = call.string(0)?;
                let data = read_file(call, &path)?;
                let content_type = image_type(&data).ok_or_else(|| Fault::application("The specified file wasn't found."))?;
                this.0.fill_with_picture(&data, content_type)?;
                set_tiles(&*this.0, |tiles| *tiles = PictureMode::REPEATED)
            })
            .method("Background", |_, this| set_fill(&*this.0, &Fill::None));
        add_tiles(class);
    });
    add_stops(library);
}

/// How the picture of a fill covers its area.
fn tiles_of(object: &dyn DrawnObject) -> Outcome<PictureMode> {
    match fill_of(object)? {
        Fill::Picture(own) => Ok(own.mode.unwrap_or(PictureMode::REPEATED)),
        _ => Err(Fault::application("This member can only be accessed for a fill with a picture.")),
    }
}

fn set_tiles(object: &dyn DrawnObject, change: impl FnOnce(&mut PictureMode)) -> Outcome<()> {
    let mut mode = tiles_of(object)?;
    change(&mut mode);
    let Fill::Picture(mut own) = fill_of(object)? else { return Ok(()) };
    own.mode = Some(mode);
    set_fill(object, &Fill::Picture(own))
}

/// The places of tiles in the order of `MsoTextureAlignment`.
const ALIGNMENTS: [Alignment; 9] = [
    Alignment::TopLeft,
    Alignment::Top,
    Alignment::TopRight,
    Alignment::Left,
    Alignment::Center,
    Alignment::Right,
    Alignment::BottomLeft,
    Alignment::Bottom,
    Alignment::BottomRight,
];

fn add_tiles(class: &mut ClassBuilder<'_, FillFormat>) {
    /// A number of tiles, where a picture that is stretched has the usual one.
    fn read(this: &FillFormat, usual: f64, read: fn((i64, i64), (i32, i32)) -> f64) -> Outcome {
        Ok(Value::Single(match tiles_of(&*this.0)? {
            PictureMode::Tile { offset, scale, .. } => read(offset, scale),
            PictureMode::Stretch(_) => usual,
        } as f32))
    }
    fn write(call: &mut Call<'_>, this: &FillFormat, write: fn(&mut (i64, i64), &mut (i32, i32), f64)) -> Outcome<()> {
        let value = call.number(0)?;
        set_tiles(&*this.0, |tiles| {
            if matches!(tiles, PictureMode::Stretch(_)) {
                *tiles = PictureMode::REPEATED;
            }
            if let PictureMode::Tile { offset, scale, .. } = tiles {
                write(offset, scale, value);
            }
        })
    }
    const WHOLE: f64 = 100_000.0;
    class
        .get("TextureType As MsoTextureType", |_, this| {
            let is_tiled = tiles_of(&*this.0).is_ok_and(|tiles| matches!(tiles, PictureMode::Tile { .. }));
            Ok(Value::Long(if is_tiled { 2 } else { -2 }))
        })
        .get("TextureTile As Long", |_, this| Ok(state(matches!(tiles_of(&*this.0)?, PictureMode::Tile { .. }))))
        .set("TextureTile(Value As Long)", |call, this| {
            let is_tiled = call.flag(0)?;
            set_tiles(&*this.0, |tiles| match (is_tiled, &tiles) {
                (true, PictureMode::Stretch(_)) => *tiles = PictureMode::REPEATED,
                (false, PictureMode::Tile { .. }) => *tiles = PictureMode::Stretch(RelativeInsets::ZERO),
                _ => {}
            })
        })
        .get("TextureOffsetX As Single", |_, this| read(this, 0.0, |offset, _| offset.0 as f64 / EMU_PER_POINT))
        .set("TextureOffsetX(Value As Single)", |call, this| write(call, this, |offset, _, value| offset.0 = emu(value)))
        .get("TextureOffsetY As Single", |_, this| read(this, 0.0, |offset, _| offset.1 as f64 / EMU_PER_POINT))
        .set("TextureOffsetY(Value As Single)", |call, this| write(call, this, |offset, _, value| offset.1 = emu(value)))
        .get("TextureHorizontalScale As Single", |_, this| read(this, 1.0, |_, scale| f64::from(scale.0) / WHOLE))
        .set("TextureHorizontalScale(Value As Single)", |call, this| {
            write(call, this, |_, scale, value| scale.0 = (value * WHOLE).round() as i32)
        })
        .get("TextureVerticalScale As Single", |_, this| read(this, 1.0, |_, scale| f64::from(scale.1) / WHOLE))
        .set("TextureVerticalScale(Value As Single)", |call, this| {
            write(call, this, |_, scale, value| scale.1 = (value * WHOLE).round() as i32)
        })
        .get("TextureAlignment As MsoTextureAlignment", |_, this| {
            Ok(Value::Long(match tiles_of(&*this.0)? {
                PictureMode::Tile { alignment, .. } => {
                    ALIGNMENTS.iter().position(|known| *known == alignment).map_or(-2, |at| at as i32)
                }
                PictureMode::Stretch(_) => 0,
            }))
        })
        .set("TextureAlignment(Value As MsoTextureAlignment)", |call, this| {
            let at = usize::try_from(call.long(0)?).ok();
            let chosen = *at.and_then(|at| ALIGNMENTS.get(at)).ok_or_else(Fault::argument)?;
            set_tiles(&*this.0, |tiles| {
                if let PictureMode::Tile { alignment, .. } = tiles {
                    *alignment = chosen;
                }
            })
        });
}

/// `Set fill.ForeColor = other.ForeColor` is not in the object model, but `fill.ForeColor = number`
/// gives the color its usual property.
fn color_from(call: &mut Call<'_>, this: &FillFormat, is_second: bool) -> Outcome<()> {
    let color = DrawingColor::rgb(rgb_of_number(call.long(0)?));
    this.change(|fill| set_color(fill, is_second, color))
}

fn add_stops(library: &mut Library) {
    library.class::<GradientStops>("GradientStops", |class| {
        fn item(call: &mut Call<'_>, this: &GradientStops) -> Outcome {
            let count = stops_of(&*this.0)?.stops.len();
            let at = usize::try_from(call.long(0)? - 1).ok().filter(|at| *at < count).ok_or_else(|| Fault::error(9))?;
            Ok(Object::new(Stop(this.0.clone(), at)).into())
        }
        class
            .get("Count As Long", |_, this| Ok(Value::Long(stops_of(&*this.0)?.stops.len() as i32)))
            .get("Item(Index As Long) As GradientStop", item)
            .is_default()
            .items(|_, this| {
                let (object, count, mut at) = (this.0.clone(), stops_of(&*this.0)?.stops.len(), 0);
                Ok(Box::new(move |_| {
                    at += 1;
                    Ok((at <= count).then(|| Object::new(Stop(object.clone(), at - 1)).into()))
                }))
            });
        const INSERT: [&str; 2] = [
            "Insert(RGB As Long, Position As Single, [Transparency As Single], [Index As Long])",
            "Insert2(RGB As Long, Position As Single, [Transparency As Single], [Index As Long], [Brightness As Single])",
        ];
        for insert in INSERT {
            class.method(insert, |call, this| {
                let mut color = DrawingColor::rgb(rgb_of_number(call.long(0)?));
                let position = (part_of_one(call, 1)? * 100_000.0).round() as i32;
                set_transparency(&mut color, if call.has(2) { part_of_one(call, 2)? } else { 0.0 });
                set_stops(&*this.0, |own| {
                    let at = own.stops.partition_point(|stop| stop.position <= position);
                    own.stops.insert(at, GradientStop { position, color });
                })
            });
        }
        class.method("Delete([Index As Long])", |call, this| {
            let at = call.long_or(0, 1)?;
            let count = stops_of(&*this.0)?.stops.len();
            let at = usize::try_from(at - 1).ok().filter(|at| *at < count && count > 2).ok_or_else(Fault::argument)?;
            set_stops(&*this.0, |own| {
                own.stops.remove(at);
            })
        });
    });
    library.class::<Stop>("GradientStop", |class| {
        fn stop(this: &Stop) -> Outcome<GradientStop> {
            stops_of(&*this.0)?.stops.get(this.1).cloned().ok_or_else(|| Fault::error(424))
        }
        fn change(this: &Stop, change: impl FnOnce(&mut GradientStop)) -> Outcome<()> {
            set_stops(&*this.0, |own| {
                if let Some(stop) = own.stops.get_mut(this.1) {
                    change(stop);
                }
            })
        }
        class
            .get("Position As Single", |_, this| Ok(Value::Single((f64::from(stop(this)?.position) / 100_000.0) as f32)))
            .set("Position(Value As Single)", |call, this| {
                let position = (part_of_one(call, 0)? * 100_000.0).round() as i32;
                change(this, |stop| stop.position = position)
            })
            .get("Transparency As Single", |_, this| Ok(Value::Single(transparency_of(&stop(this)?.color) as f32)))
            .set("Transparency(Value As Single)", |call, this| {
                let value = part_of_one(call, 0)?;
                change(this, |stop| set_transparency(&mut stop.color, value))
            });
        class.member(CallKind::Get, "Color As ColorFormat", |call| {
            let this = super::this::<Stop>(call.this.as_ref())?;
            let at = this.1;
            let read = move |object: &dyn DrawnObject| Ok(stops_of(object)?.stops.get(at).map(|stop| stop.color.clone()));
            let write = move |object: &dyn DrawnObject, color: DrawingColor| {
                set_stops(object, |own| {
                    if let Some(stop) = own.stops.get_mut(at) {
                        stop.color = color;
                    }
                })
            };
            Ok(Object::new(ColorFormat::new(&this.0, read, write)).into())
        });
    });
}

/// A file of the system that the macro runs on.
pub fn read_file(call: &Call<'_>, path: &str) -> Outcome<Vec<u8>> {
    // Without files there is nothing that a macro can read.
    let files = call.machine.environment().files().ok_or_else(|| Fault::error(70))?;
    files.read(path)
}

/// The content type of an image, by how it begins.
pub fn image_type(data: &[u8]) -> Option<&'static str> {
    Some(match data {
        [0x89, b'P', b'N', b'G', ..] => "image/png",
        [0xFF, 0xD8, 0xFF, ..] => "image/jpeg",
        [b'G', b'I', b'F', b'8', ..] => "image/gif",
        [b'B', b'M', ..] => "image/bmp",
        [b'I', b'I', 0x2A, 0, ..] | [b'M', b'M', 0, 0x2A, ..] => "image/tiff",
        [1, 0, 0, 0, ..] if data.get(40..44) == Some(b" EMF") => "image/x-emf",
        [0xD7, 0xCD, 0xC6, 0x9A, ..] => "image/x-wmf",
        _ if data.starts_with(b"<svg") || data.starts_with(b"<?xml") => "image/svg+xml",
        _ => return None,
    })
}
