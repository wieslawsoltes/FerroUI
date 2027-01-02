//! How cells look: `Font`, `Interior`, `Borders` and the numbers for colors.
//!
//! The same objects belong to cells, to styles, to rules of conditional formats and to the texts of
//! charts. [`Formatted`] is what they have in common.

use crate::excel::failed;
use crate::Excel;
use ferroui_spreadsheet_core::style::{
    Border, BorderStyle, Exact, Fill, FontPosition, FontScheme, GradientFill, HorizontalAlignment, PatternType, ReadingOrder,
    Underline, VerticalAlignment,
};
use ferroui_spreadsheet_core::{CellStyle, Color, Palette, StyleChange};
use ferroui_visualbasic_runtime::{Call, ClassBuilder, Fault, HostObject, Library, Object, Outcome, Value};
use std::rc::Rc;
use std::sync::Arc;

/// Something with a format.
pub(crate) trait Formatted {
    fn excel(&self) -> &Excel;
    /// The object that the font or the border belongs to.
    fn parent(&self) -> Object;
    /// The looks of all parts, without those that are the same.
    fn styles(&self) -> Outcome<Vec<Arc<CellStyle>>>;
    fn palette(&self) -> Outcome<Arc<Palette>>;
    fn change(&self, change: &StyleChange) -> Outcome<()>;
    /// The borders on a side of the whole, where it is a range of cells.
    fn borders(&self, side: Side) -> Outcome<Vec<Border>> {
        Ok(self.styles()?.iter().map(|style| side.of(style)).collect())
    }
    /// The fonts of the theme for headings and texts.
    fn theme_fonts(&self) -> Outcome<(Arc<str>, Arc<str>)> {
        Ok(("Calibri Light".into(), "Calibri".into()))
    }
}

/// What all parts have; `Null` where they differ.
pub(crate) fn common_value<T: PartialEq>(values: impl IntoIterator<Item = T>, to_value: impl FnOnce(T) -> Value) -> Value {
    let mut values = values.into_iter();
    let Some(first) = values.next() else { return Value::Null };
    if values.all(|value| value == first) {
        to_value(first)
    } else {
        Value::Null
    }
}

/// `RGB(red, green, blue)` has red in the lowest byte.
pub(crate) fn color_number(argb: u32) -> i32 {
    ((argb & 0xFF) << 16 | argb & 0xFF00 | argb >> 16 & 0xFF) as i32
}

pub(crate) fn color_of_number(number: i32) -> Color {
    Color::Argb(0xFF00_0000 | color_number(number as u32 & 0xFF_FFFF) as u32)
}

/// The color of a number of Visual Basic as `0xRRGGBB`.
pub(crate) fn rgb_of_number(number: i32) -> u32 {
    color_number(number as u32 & 0xFF_FFFF) as u32
}

pub(crate) const NONE: i32 = -4142;
pub(crate) const AUTOMATIC: i32 = -4105;

/// The color of an argument, which can be larger than a Long as a Double.
pub(crate) fn color_argument(call: &mut Call<'_>, at: usize) -> Outcome<Color> {
    Ok(color_of_number(call.number(at)? as i64 as i32))
}

/// `ColorIndex`: a place in the palette of 56 colors.
fn color_index(palette: &Palette, color: Color, none: i32) -> i32 {
    match color {
        Color::Automatic => none,
        Color::Indexed { index: index @ 8..64, .. } => i32::from(index) - 7,
        other => {
            let Some(argb) = palette.resolve(other) else { return none };
            let distance = |known: u32| {
                let part = |shift: u32| {
                    let difference = (known >> shift & 0xFF) as i32 - (argb >> shift & 0xFF) as i32;
                    difference * difference
                };
                part(0) + part(8) + part(16)
            };
            let known = (8..64_u8).filter_map(|index| {
                let color = palette.resolve(Color::Indexed { index, tint: Exact(0.0) })?;
                Some((distance(color), i32::from(index) - 7))
            });
            known.min().map_or(1, |(_, index)| index)
        }
    }
}

pub(crate) fn color_of_index(index: i32) -> Outcome<Option<Color>> {
    match index {
        NONE => Ok(None),
        AUTOMATIC | 0 => Ok(Some(Color::Automatic)),
        1..=56 => Ok(Some(Color::Indexed { index: index as u8 + 7, tint: Exact(0.0) })),
        _ => Err(failed("Unable to set the ColorIndex property")),
    }
}

/// `ThemeColor`: the numbers begin at 1.
pub(crate) fn theme_color(number: i32) -> Outcome<Color> {
    match number {
        1..=12 => Ok(Color::theme(number as u8 - 1, 0.0)),
        _ => Err(Fault::argument()),
    }
}

fn theme_number(color: Color) -> Value {
    match color {
        Color::Theme { index, .. } => Value::Long(i32::from(index) + 1),
        _ => Value::Long(NONE),
    }
}

fn tint_of(color: Color) -> f64 {
    match color {
        Color::Theme { tint, .. } | Color::Indexed { tint, .. } => tint.0,
        _ => 0.0,
    }
}

pub(crate) fn with_tint(color: Color, by: f64) -> Color {
    match color {
        Color::Theme { index, .. } => Color::Theme { index, tint: Exact(by.clamp(-1.0, 1.0)) },
        Color::Indexed { index, .. } => Color::Indexed { index, tint: Exact(by.clamp(-1.0, 1.0)) },
        other => other,
    }
}

/// The value of `Color`. An automatic one is black for texts and white for areas.
fn color_value(palette: &Palette, color: Color, automatic: i32) -> Value {
    Value::Double(f64::from(palette.resolve(color).map_or(automatic, color_number)))
}

// ---- Font ----

/// `Font`
pub(crate) struct Font(pub Rc<dyn Formatted>);

impl HostObject for Font {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "Font")
    }
}

const UNDERLINES: [(Underline, i32); 5] = [
    (Underline::None, NONE),
    (Underline::Single, 2),
    (Underline::Double, -4119),
    (Underline::SingleAccounting, 4),
    (Underline::DoubleAccounting, 5),
];

pub(crate) fn number_of<T: PartialEq + Copy>(known: &[(T, i32)], value: T) -> Value {
    known.iter().find(|(own, _)| *own == value).map_or(Value::Null, |(_, number)| Value::Long(*number))
}

pub(crate) fn of_number<T: Copy>(known: &[(T, i32)], number: i32) -> Outcome<T> {
    known.iter().find(|(_, own)| *own == number).map(|(value, _)| *value).ok_or_else(Fault::argument)
}

impl Font {
    fn get<T: PartialEq>(&self, read: impl Fn(&CellStyle) -> T, to_value: impl FnOnce(T) -> Value) -> Outcome {
        Ok(common_value(self.0.styles()?.iter().map(|style| read(style)), to_value))
    }

    fn color(&self) -> Outcome<Color> {
        Ok(self.0.styles()?.first().map_or(Color::Automatic, |style| style.font.color))
    }
}

fn add_font(class: &mut ClassBuilder<'_, Font>) {
    class
        .get("Name As Variant", |_, this| this.get(|style| style.font.name.clone(), |name| Value::text(&*name)))
        .set("Name(Value)", |call, this| {
            let name = call.string(0)?;
            this.0.change(&StyleChange { font_name: Some(name.into()), ..Default::default() })
        })
        .get("Size As Variant", |_, this| this.get(|style| style.font.size, |size| Value::Double(size.0)))
        .set("Size(Value)", |call, this| {
            let size = call.number(0)?;
            if !(1.0..=409.0).contains(&size) {
                return Err(failed("Unable to set the Size property of the Font class"));
            }
            this.0.change(&StyleChange { font_size: Some(Exact((size * 2.0).round() / 2.0)), ..Default::default() })
        })
        .get("Bold As Variant", |_, this| this.get(|style| style.font.bold, Value::Boolean))
        .set("Bold(Value)", |call, this| this.0.change(&StyleChange { bold: Some(call.flag(0)?), ..Default::default() }))
        .get("Italic As Variant", |_, this| this.get(|style| style.font.italic, Value::Boolean))
        .set("Italic(Value)", |call, this| this.0.change(&StyleChange { italic: Some(call.flag(0)?), ..Default::default() }))
        .get("Strikethrough As Variant", |_, this| this.get(|style| style.font.strikethrough, Value::Boolean))
        .set("Strikethrough(Value)", |call, this| {
            this.0.change(&StyleChange { strikethrough: Some(call.flag(0)?), ..Default::default() })
        })
        .get("Underline As Variant", |_, this| {
            this.get(|style| style.font.underline, |underline| number_of(&UNDERLINES, underline))
        })
        .set("Underline(Value)", |call, this| {
            let underline = match call.plain(0)? {
                Value::Boolean(true) => Underline::Single,
                Value::Boolean(false) => Underline::None,
                other => of_number(&UNDERLINES, other.to_i32()?)?,
            };
            this.0.change(&StyleChange { underline: Some(underline), ..Default::default() })
        })
        .get("Superscript As Variant", |_, this| {
            this.get(|style| style.font.position == FontPosition::Superscript, Value::Boolean)
        })
        .set("Superscript(Value)", |call, this| {
            let position = if call.flag(0)? { FontPosition::Superscript } else { FontPosition::Baseline };
            this.0.change(&StyleChange { position: Some(position), ..Default::default() })
        })
        .get("Subscript As Variant", |_, this| this.get(|style| style.font.position == FontPosition::Subscript, Value::Boolean))
        .set("Subscript(Value)", |call, this| {
            let position = if call.flag(0)? { FontPosition::Subscript } else { FontPosition::Baseline };
            this.0.change(&StyleChange { position: Some(position), ..Default::default() })
        })
        .get("FontStyle As Variant", |_, this| {
            this.get(
                |style| (style.font.bold, style.font.italic),
                |style| {
                    Value::text(match style {
                        (false, false) => "Regular",
                        (true, false) => "Bold",
                        (false, true) => "Italic",
                        (true, true) => "Bold Italic",
                    })
                },
            )
        })
        .set("FontStyle(Value)", |call, this| {
            let text = call.string(0)?.to_lowercase();
            let (bold, italic) = (text.contains("bold"), text.contains("italic"));
            this.0.change(&StyleChange { bold: Some(bold), italic: Some(italic), ..Default::default() })
        })
        .get("ThemeFont As XlThemeFont", |_, this| {
            let of = |scheme| match scheme {
                FontScheme::None => Value::Long(0),
                FontScheme::Major => Value::Long(1),
                FontScheme::Minor => Value::Long(2),
            };
            this.get(|style| style.font.scheme, of)
        })
        .set("ThemeFont(Value As XlThemeFont)", |call, this| {
            let (heading, body) = this.0.theme_fonts()?;
            let (scheme, name) = match call.long(0)? {
                1 => (FontScheme::Major, Some(heading)),
                2 => (FontScheme::Minor, Some(body)),
                _ => (FontScheme::None, None),
            };
            this.0.change(&StyleChange { font_scheme: Some(scheme), font_name: name, ..Default::default() })
        });
    add_font_colors(class);
}

fn add_font_colors(class: &mut ClassBuilder<'_, Font>) {
    fn set(this: &Font, color: Color) -> Outcome<()> {
        this.0.change(&StyleChange { font_color: Some(color), ..Default::default() })
    }
    class
        .get("Color As Variant", |_, this| {
            let palette = this.0.palette()?;
            let colors = this.0.styles()?;
            Ok(common_value(colors.iter().map(|style| palette.resolve(style.font.color)), |color| {
                Value::Double(f64::from(color.map_or(0, color_number)))
            }))
        })
        .set("Color(Value)", |call, this| set(this, color_argument(call, 0)?))
        .get("ColorIndex As Variant", |_, this| {
            let palette = this.0.palette()?;
            this.get(|style| color_index(&palette, style.font.color, AUTOMATIC), Value::Long)
        })
        .set("ColorIndex(Value)", |call, this| set(this, color_of_index(call.long(0)?)?.unwrap_or(Color::Automatic)))
        .get("ThemeColor As Variant", |_, this| this.get(|style| style.font.color, theme_number))
        .set("ThemeColor(Value)", |call, this| set(this, theme_color(call.long(0)?)?))
        .get("TintAndShade As Variant", |_, this| this.get(|style| style.font.color, |color| Value::Double(tint_of(color))))
        .set("TintAndShade(Value)", |call, this| {
            let by = call.number(0)?;
            set(this, with_tint(this.color()?, by))
        });
}

// ---- Interior ----

/// `Interior`
pub(crate) struct Interior(pub Rc<dyn Formatted>);

impl HostObject for Interior {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "Interior")
    }
}

pub(crate) const PATTERNS: [(PatternType, i32); 19] = [
    (PatternType::None, NONE),
    (PatternType::Solid, 1),
    (PatternType::Gray125, 17),
    (PatternType::Gray0625, 18),
    (PatternType::LightGray, -4124),
    (PatternType::MediumGray, -4125),
    (PatternType::DarkGray, -4126),
    (PatternType::DarkHorizontal, -4128),
    (PatternType::DarkVertical, -4166),
    (PatternType::DarkDown, -4121),
    (PatternType::DarkUp, -4162),
    (PatternType::DarkGrid, 9),
    (PatternType::DarkTrellis, 10),
    (PatternType::LightHorizontal, 11),
    (PatternType::LightVertical, 12),
    (PatternType::LightDown, 13),
    (PatternType::LightUp, 14),
    (PatternType::LightGrid, 15),
    (PatternType::LightTrellis, 16),
];

const LINEAR_GRADIENT: i32 = 4000;
const RECTANGULAR_GRADIENT: i32 = 4001;

/// The pattern of a fill, the color of the area and that of the lines. A solid fill is an area.
fn parts_of(fill: &Fill) -> (PatternType, Color, Color) {
    match fill {
        Fill::Pattern { pattern: PatternType::Solid, foreground, background } => (PatternType::Solid, *foreground, *background),
        Fill::Pattern { pattern, foreground, background } => (*pattern, *background, *foreground),
        Fill::Gradient(gradient) => {
            (PatternType::Solid, gradient.stops.first().map_or(Color::Automatic, |stop| stop.1), Color::Automatic)
        }
    }
}

fn fill_of((pattern, area, lines): (PatternType, Color, Color)) -> Fill {
    match pattern {
        PatternType::Solid => Fill::Pattern { pattern, foreground: area, background: lines },
        _ => Fill::Pattern { pattern, foreground: lines, background: area },
    }
}

impl Interior {
    fn get<T: PartialEq>(&self, read: impl Fn(&Fill) -> T, to_value: impl FnOnce(T) -> Value) -> Outcome {
        Ok(common_value(self.0.styles()?.iter().map(|style| read(&style.fill)), to_value))
    }

    fn fill(&self) -> Outcome<Fill> {
        Ok(self.0.styles()?.first().map_or(
            Fill::Pattern { pattern: PatternType::None, foreground: Color::Automatic, background: Color::Automatic },
            |style| style.fill.clone(),
        ))
    }

    fn set(&self, fill: Fill) -> Outcome<()> {
        self.0.change(&StyleChange { fill: Some(fill), ..Default::default() })
    }

    /// Gives the area a color. Without a pattern it is filled then.
    fn set_area(&self, color: Color) -> Outcome<()> {
        let (pattern, _, lines) = parts_of(&self.fill()?);
        let pattern = if pattern == PatternType::None { PatternType::Solid } else { pattern };
        self.set(fill_of((pattern, color, lines)))
    }

    fn set_lines(&self, color: Color) -> Outcome<()> {
        let (pattern, area, _) = parts_of(&self.fill()?);
        self.set(fill_of((pattern, area, color)))
    }
}

fn add_interior(class: &mut ClassBuilder<'_, Interior>) {
    const WHITE: i32 = 0xFF_FFFF;
    class
        .get("Color As Variant", |_, this| {
            let palette = this.0.palette()?;
            this.get(parts_of, |(pattern, area, _)| match pattern {
                PatternType::None => Value::Double(f64::from(WHITE)),
                _ => color_value(&palette, area, WHITE),
            })
        })
        .set("Color(Value)", |call, this| this.set_area(color_argument(call, 0)?))
        .get("ColorIndex As Variant", |_, this| {
            let palette = this.0.palette()?;
            this.get(
                |fill| match parts_of(fill) {
                    (PatternType::None, ..) => NONE,
                    (_, area, _) => color_index(&palette, area, AUTOMATIC),
                },
                Value::Long,
            )
        })
        .set("ColorIndex(Value)", |call, this| match color_of_index(call.long(0)?)? {
            Some(color) => this.set_area(color),
            None => this.set(fill_of((PatternType::None, Color::Automatic, Color::Automatic))),
        })
        .get("ThemeColor As Variant", |_, this| this.get(|fill| parts_of(fill).1, theme_number))
        .set("ThemeColor(Value)", |call, this| this.set_area(theme_color(call.long(0)?)?))
        .get("TintAndShade As Variant", |_, this| this.get(|fill| tint_of(parts_of(fill).1), Value::Double))
        .set("TintAndShade(Value)", |call, this| {
            let (by, fill) = (call.number(0)?, this.fill()?);
            let (pattern, area, lines) = parts_of(&fill);
            if pattern == PatternType::None {
                return Ok(());
            }
            this.set(fill_of((pattern, with_tint(area, by), lines)))
        })
        .get("Pattern As Variant", |_, this| {
            this.get(
                |fill| match fill {
                    Fill::Gradient(gradient) if gradient.path.is_some() => RECTANGULAR_GRADIENT,
                    Fill::Gradient(_) => LINEAR_GRADIENT,
                    other => number_of(&PATTERNS, parts_of(other).0).to_i32().unwrap_or(NONE),
                },
                Value::Long,
            )
        })
        .set("Pattern(Value)", |call, this| {
            let number = call.long(0)?;
            if matches!(number, LINEAR_GRADIENT | RECTANGULAR_GRADIENT) {
                let (_, area, _) = parts_of(&this.fill()?);
                let path = (number == RECTANGULAR_GRADIENT).then_some([Exact(0.5); 4]);
                let stops = vec![(Exact(0.0), Color::theme(0, 0.0)), (Exact(1.0), area)];
                return this.set(Fill::Gradient(Arc::new(GradientFill { angle: Exact(0.0), path, stops })));
            }
            let pattern = if number == AUTOMATIC { PatternType::Solid } else { of_number(&PATTERNS, number)? };
            let (_, area, lines) = parts_of(&this.fill()?);
            this.set(fill_of((pattern, area, lines)))
        })
        .get("PatternColor As Variant", |_, this| {
            let palette = this.0.palette()?;
            this.get(|fill| parts_of(fill).2, |color| color_value(&palette, color, 0))
        })
        .set("PatternColor(Value)", |call, this| this.set_lines(color_argument(call, 0)?))
        .get("PatternColorIndex As Variant", |_, this| {
            let palette = this.0.palette()?;
            this.get(|fill| color_index(&palette, parts_of(fill).2, AUTOMATIC), Value::Long)
        })
        .set("PatternColorIndex(Value)", |call, this| this.set_lines(color_of_index(call.long(0)?)?.unwrap_or(Color::Automatic)))
        .get("PatternThemeColor As Variant", |_, this| this.get(|fill| parts_of(fill).2, theme_number))
        .set("PatternThemeColor(Value)", |call, this| this.set_lines(theme_color(call.long(0)?)?))
        .get("PatternTintAndShade As Variant", |_, this| this.get(|fill| tint_of(parts_of(fill).2), Value::Double))
        .set("PatternTintAndShade(Value)", |call, this| {
            let by = call.number(0)?;
            let (pattern, _, lines) = parts_of(&this.fill()?);
            if pattern == PatternType::None {
                Ok(())
            } else {
                this.set_lines(with_tint(lines, by))
            }
        })
        .get("Gradient As Object", |_, this| match this.fill()? {
            Fill::Gradient(_) => Ok(Object::new(Gradient(this.0.clone())).into()),
            _ => Err(failed("Unable to get the Gradient property of the Interior class")),
        });
}

/// `Interior.Gradient`
struct Gradient(Rc<dyn Formatted>);

impl HostObject for Gradient {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "LinearGradient")
    }
}

impl Gradient {
    fn read(&self) -> Outcome<GradientFill> {
        match self.0.styles()?.first().map(|style| style.fill.clone()) {
            Some(Fill::Gradient(gradient)) => Ok(GradientFill::clone(&gradient)),
            _ => Err(Fault::error(91)),
        }
    }

    fn change(&self, change: impl FnOnce(&mut GradientFill)) -> Outcome<()> {
        let mut gradient = self.read()?;
        change(&mut gradient);
        self.0.change(&StyleChange { fill: Some(Fill::Gradient(Arc::new(gradient))), ..Default::default() })
    }
}

struct ColorStops(Rc<Gradient>);

impl HostObject for ColorStops {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "ColorStops")
    }
}

struct ColorStop {
    gradient: Rc<Gradient>,
    at: usize,
}

impl HostObject for ColorStop {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "ColorStop")
    }
}

impl ColorStop {
    fn color(&self) -> Outcome<Color> {
        self.gradient.read()?.stops.get(self.at).map(|stop| stop.1).ok_or_else(|| Fault::error(9))
    }

    fn set(&self, color: Color) -> Outcome<()> {
        let at = self.at;
        self.gradient.change(|gradient| {
            if let Some(stop) = gradient.stops.get_mut(at) {
                stop.1 = color;
            }
        })
    }
}

fn add_gradients(library: &mut Library) {
    library.class::<Gradient>("LinearGradient", |class| {
        class
            .get("Degree As Double", |_, this| Ok(Value::Double(this.read()?.angle.0)))
            .set("Degree(Value As Double)", |call, this| {
                let angle = call.number(0)?;
                this.change(|gradient| gradient.angle = Exact(angle))
            })
            .get("ColorStops As ColorStops", |_, this| Ok(Object::new(ColorStops(Rc::new(Gradient(this.0.clone())))).into()));
        for (at, name) in ["RectangleLeft", "RectangleTop", "RectangleRight", "RectangleBottom"].into_iter().enumerate() {
            use ferroui_visualbasic_runtime::CallKind;
            let of = |call: &Call<'_>| -> Outcome<Gradient> {
                let this = call.this.clone().ok_or_else(|| Fault::error(91))?;
                this.downcast::<Gradient>().map(|own| Gradient(own.0.clone())).ok_or_else(|| Fault::error(438))
            };
            class.member(CallKind::Get, format!("{name} As Double"), move |call| {
                Ok(Value::Double(of(call)?.read()?.path.map_or(0.0, |path| path[at].0)))
            });
            class.member(CallKind::Let, format!("{name}(Value As Double)"), move |call| {
                let value = call.number(0)?;
                of(call)?.change(|gradient| gradient.path.get_or_insert([Exact(0.0); 4])[at] = Exact(value))?;
                Ok(Value::Empty)
            });
        }
    });
    library.class::<ColorStops>("ColorStops", |class| {
        class
            .get("Count As Long", |_, this| Ok(Value::Long(this.0.read()?.stops.len() as i32)))
            .get("Item(Index As Long) As ColorStop", |call, this| {
                let count = this.0.read()?.stops.len();
                let at = usize::try_from(call.long(0)? - 1).ok().filter(|at| *at < count).ok_or_else(|| Fault::error(9))?;
                Ok(Object::new(ColorStop { gradient: this.0.clone(), at }).into())
            })
            .is_default()
            .method("Clear", |_, this| this.0.change(|gradient| gradient.stops.clear()))
            .function("Add(Position As Double) As ColorStop", |call, this| {
                let position = call.number(0)?.clamp(0.0, 1.0);
                let mut at = 0;
                this.0.change(|gradient| {
                    at = gradient.stops.iter().take_while(|stop| stop.0 .0 <= position).count();
                    gradient.stops.insert(at, (Exact(position), Color::Automatic));
                })?;
                Ok(Object::new(ColorStop { gradient: this.0.clone(), at }).into())
            })
            .items(|_, this| {
                let (gradient, count, mut at) = (this.0.clone(), this.0.read()?.stops.len(), 0);
                Ok(Box::new(move |_| {
                    at += 1;
                    Ok((at <= count).then(|| Object::new(ColorStop { gradient: gradient.clone(), at: at - 1 }).into()))
                }))
            });
    });
    library.class::<ColorStop>("ColorStop", |class| {
        class
            .get("Color As Variant", |_, this| Ok(color_value(&*this.gradient.0.palette()?, this.color()?, 0)))
            .set("Color(Value)", |call, this| this.set(color_argument(call, 0)?))
            .get("ThemeColor As Long", |_, this| Ok(theme_number(this.color()?)))
            .set("ThemeColor(Value As Long)", |call, this| this.set(theme_color(call.long(0)?)?))
            .get("TintAndShade As Variant", |_, this| Ok(Value::Double(tint_of(this.color()?))))
            .set("TintAndShade(Value)", |call, this| {
                let by = call.number(0)?;
                this.set(with_tint(this.color()?, by))
            })
            .get("Position As Double", |_, this| {
                let stops = this.gradient.read()?.stops;
                stops.get(this.at).map(|stop| Value::Double(stop.0 .0)).ok_or_else(|| Fault::error(9))
            })
            .method("Delete", |_, this| {
                let at = this.at;
                this.gradient.change(|gradient| {
                    if at < gradient.stops.len() {
                        gradient.stops.remove(at);
                    }
                })
            });
    });
}

// ---- Borders ----

/// The borders that a `Border` stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Side {
    /// Those around and between the cells, without the diagonal ones.
    All,
    Left,
    Right,
    Top,
    Bottom,
    InnerHorizontal,
    InnerVertical,
    /// The side of each cell: `xlLeft`.
    EachLeft,
    EachRight,
    EachTop,
    EachBottom,
    DiagonalDown,
    DiagonalUp,
}

impl Side {
    pub(crate) fn of_number(number: i32) -> Outcome<Self> {
        Ok(match number {
            5 => Self::DiagonalDown,
            6 => Self::DiagonalUp,
            7 => Self::Left,
            8 => Self::Top,
            9 => Self::Bottom,
            10 => Self::Right,
            11 => Self::InnerVertical,
            12 => Self::InnerHorizontal,
            -4131 | 1 => Self::EachLeft,
            -4152 | 2 => Self::EachRight,
            -4160 | 3 => Self::EachTop,
            -4107 | 4 => Self::EachBottom,
            _ => return Err(failed("Unable to get the Item property of the Borders class")),
        })
    }

    /// The border of one style on this side.
    pub(crate) fn of(self, style: &CellStyle) -> Border {
        let borders = &style.borders;
        match self {
            Self::All | Self::Left | Self::EachLeft | Self::InnerVertical => borders.left,
            Self::Right | Self::EachRight => borders.right,
            Self::Top | Self::EachTop | Self::InnerHorizontal => borders.top,
            Self::Bottom | Self::EachBottom => borders.bottom,
            Self::DiagonalDown if borders.diagonal_down => borders.diagonal,
            Self::DiagonalUp if borders.diagonal_up => borders.diagonal,
            Self::DiagonalDown | Self::DiagonalUp => Border::default(),
        }
    }

    pub(crate) fn change(self, border: Border, old: Option<&CellStyle>) -> StyleChange {
        let some = Some(border);
        let mut change = StyleChange::default();
        match self {
            Self::All => {
                (change.left, change.right, change.top, change.bottom) = (some, some, some, some);
                (change.inner_horizontal, change.inner_vertical) = (some, some);
            }
            Self::Left => change.left = some,
            Self::Right => change.right = some,
            Self::Top => change.top = some,
            Self::Bottom => change.bottom = some,
            Self::InnerHorizontal => change.inner_horizontal = some,
            Self::InnerVertical => change.inner_vertical = some,
            Self::EachLeft | Self::EachRight => {
                change.inner_vertical = some;
                *(if self == Self::EachLeft { &mut change.left } else { &mut change.right }) = some;
            }
            Self::EachTop | Self::EachBottom => {
                change.inner_horizontal = some;
                *(if self == Self::EachTop { &mut change.top } else { &mut change.bottom }) = some;
            }
            Self::DiagonalDown | Self::DiagonalUp => {
                // Both have the same line.
                let (up, down) = old.map_or((false, false), |old| (old.borders.diagonal_up, old.borders.diagonal_down));
                let is_there = !border.is_none();
                let (up, down) = if self == Self::DiagonalUp { (is_there, down) } else { (up, is_there) };
                let line = if is_there { border } else { old.map_or(border, |old| old.borders.diagonal) };
                change.diagonal = Some((if up || down { line } else { Border::default() }, up, down));
            }
        }
        change
    }
}

/// The styles of borders as `LineStyle` and `Weight`.
const LINES: [(BorderStyle, i32, i32); 14] = [
    (BorderStyle::None, NONE, 2),
    (BorderStyle::Hair, 1, 1),
    (BorderStyle::Thin, 1, 2),
    (BorderStyle::Medium, 1, -4138),
    (BorderStyle::Thick, 1, 4),
    (BorderStyle::Dotted, -4118, 2),
    (BorderStyle::Dashed, -4115, 2),
    (BorderStyle::MediumDashed, -4115, -4138),
    (BorderStyle::DashDot, 4, 2),
    (BorderStyle::MediumDashDot, 4, -4138),
    (BorderStyle::DashDotDot, 5, 2),
    (BorderStyle::MediumDashDotDot, 5, -4138),
    (BorderStyle::SlantDashDot, 13, -4138),
    (BorderStyle::Double, -4119, 4),
];

pub(crate) fn line_of(style: BorderStyle) -> (i32, i32) {
    LINES.iter().find(|(own, ..)| *own == style).map_or((NONE, 2), |(_, line, weight)| (*line, *weight))
}

/// The style of a border with this line and weight, or the nearest one.
fn border_style(line: i32, weight: i32, keeps_weight: bool) -> Outcome<BorderStyle> {
    let line = if line == AUTOMATIC { 1 } else { line };
    let weight = if weight == AUTOMATIC { 2 } else { weight };
    let exact = LINES.iter().find(|(_, own, own_weight)| *own == line && *own_weight == weight);
    // A weight that a line does not have changes it to a full line.
    let other = if keeps_weight { LINES.iter().find(|(_, own, own_weight)| *own == 1 && *own_weight == weight) } else { None };
    let any = || LINES.iter().find(|(_, own, _)| *own == line && !keeps_weight);
    exact
        .or(other)
        .or_else(any)
        .map(|(style, ..)| *style)
        .ok_or_else(|| failed("Unable to set the LineStyle property of the Border class"))
}

pub(crate) fn border_from(line: i32, weight: i32, color: Color) -> Outcome<Border> {
    Ok(Border::new(border_style(line, weight, false)?, color))
}

/// `Borders` and `Border`
pub(crate) struct Borders {
    pub of: Rc<dyn Formatted>,
    pub side: Option<Side>,
}

impl HostObject for Borders {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", if self.side.is_some() { "Border" } else { "Borders" })
    }
}

impl Borders {
    /// The sides that are asked for: without one, those of the edges and between the cells.
    fn found(&self) -> Outcome<Vec<Border>> {
        match self.side {
            Some(side) => self.of.borders(side),
            None => {
                let mut all = Vec::new();
                for side in [Side::EachLeft, Side::EachRight, Side::EachTop, Side::EachBottom] {
                    all.extend(self.of.borders(side)?);
                }
                Ok(all)
            }
        }
    }

    fn get<T: PartialEq>(&self, read: impl Fn(Border) -> T, to_value: impl FnOnce(T) -> Value) -> Outcome {
        let found = self.found()?;
        if found.is_empty() {
            return Ok(to_value(read(Border::default())));
        }
        Ok(common_value(found.into_iter().map(read), to_value))
    }

    fn set(&self, change: impl Fn(Border) -> Outcome<Border>) -> Outcome<()> {
        let side = self.side.unwrap_or(Side::All);
        let old = self.found()?.first().copied().unwrap_or_default();
        let border = change(old)?;
        let styles = self.of.styles()?;
        self.of.change(&side.change(border, styles.first().map(|style| &**style)))
    }

    /// A color makes a thin line where there is none.
    fn set_color(&self, color: Color) -> Outcome<()> {
        self.set(|old| Ok(Border::new(if old.is_none() { BorderStyle::Thin } else { old.style }, color)))
    }
}

fn add_border(class: &mut ClassBuilder<'_, Borders>) {
    class
        .get("LineStyle As Variant", |_, this| this.get(|border| line_of(border.style).0, Value::Long))
        .set("LineStyle(Value)", |call, this| {
            let value = call.plain(0)?;
            let line = match value {
                Value::Boolean(flag) => {
                    if flag {
                        1
                    } else {
                        NONE
                    }
                }
                other => match other.to_i32()? {
                    0 => NONE,
                    number => number,
                },
            };
            this.set(|old| {
                let weight = if old.is_none() { 2 } else { line_of(old.style).1 };
                Ok(if line == NONE { Border::default() } else { border_from(line, weight, old.color)? })
            })
        })
        .get("Weight As Variant", |_, this| this.get(|border| line_of(border.style).1, Value::Long))
        .set("Weight(Value)", |call, this| {
            let weight = call.long(0)?;
            this.set(|old| {
                let line = if old.is_none() { 1 } else { line_of(old.style).0 };
                Ok(Border::new(border_style(line, weight, true)?, old.color))
            })
        })
        .get("Color As Variant", |_, this| {
            let palette = this.of.palette()?;
            this.get(|border| border.color, |color| color_value(&palette, color, 0))
        })
        .set("Color(Value)", |call, this| this.set_color(color_argument(call, 0)?))
        .get("ColorIndex As Variant", |_, this| {
            let palette = this.of.palette()?;
            this.get(|border| if border.is_none() { NONE } else { color_index(&palette, border.color, AUTOMATIC) }, Value::Long)
        })
        .set("ColorIndex(Value)", |call, this| match color_of_index(call.long(0)?)? {
            Some(color) => this.set_color(color),
            None => this.set(|_| Ok(Border::default())),
        })
        .get("ThemeColor As Variant", |_, this| this.get(|border| border.color, theme_number))
        .set("ThemeColor(Value)", |call, this| this.set_color(theme_color(call.long(0)?)?))
        .get("TintAndShade As Variant", |_, this| this.get(|border| tint_of(border.color), Value::Double))
        .set("TintAndShade(Value)", |call, this| {
            let by = call.number(0)?;
            this.set(|old| Ok(Border::new(old.style, with_tint(old.color, by))))
        });
}

// ---- alignment ----

pub(crate) const HORIZONTAL: [(HorizontalAlignment, i32); 8] = [
    (HorizontalAlignment::General, 1),
    (HorizontalAlignment::Left, -4131),
    (HorizontalAlignment::Center, -4108),
    (HorizontalAlignment::Right, -4152),
    (HorizontalAlignment::Fill, 5),
    (HorizontalAlignment::Justify, -4130),
    (HorizontalAlignment::CenterAcrossSelection, 7),
    (HorizontalAlignment::Distributed, -4117),
];

pub(crate) const VERTICAL: [(VerticalAlignment, i32); 5] = [
    (VerticalAlignment::Top, -4160),
    (VerticalAlignment::Center, -4108),
    (VerticalAlignment::Bottom, -4107),
    (VerticalAlignment::Justify, -4130),
    (VerticalAlignment::Distributed, -4117),
];

pub(crate) const READING_ORDER: [(ReadingOrder, i32); 3] =
    [(ReadingOrder::Context, -5002), (ReadingOrder::LeftToRight, -5003), (ReadingOrder::RightToLeft, -5004)];

/// An object whose cells have formats, such as a range or a style.
pub(crate) trait HasFormat: HostObject {
    fn formatted(&self) -> Rc<dyn Formatted>;
}

fn get<T: PartialEq>(this: &dyn Formatted, read: impl Fn(&CellStyle) -> T, to_value: impl FnOnce(T) -> Value) -> Outcome {
    Ok(common_value(this.styles()?.iter().map(|style| read(style)), to_value))
}

/// The properties that ranges and styles have of their own.
pub(crate) fn add_formats<T: HasFormat>(class: &mut ClassBuilder<'_, T>) {
    class
        .get("Font As Font", |_, this| Ok(Object::new(Font(this.formatted())).into()))
        .get("Interior As Interior", |_, this| Ok(Object::new(Interior(this.formatted())).into()))
        .get("Borders([Index As XlBordersIndex]) As Borders", |call, this| {
            let side = if call.has(0) { Some(Side::of_number(call.long(0)?)?) } else { None };
            Ok(Object::new(Borders { of: this.formatted(), side }).into())
        })
        .get("NumberFormat As Variant", |_, this| {
            get(&*this.formatted(), |style| style.number_format.clone(), |format| Value::text(&*format))
        })
        .set("NumberFormat(Value)", |call, this| set_number_format(call, &*this.formatted()))
        .get("NumberFormatLocal As Variant", |_, this| {
            get(&*this.formatted(), |style| style.number_format.clone(), |format| Value::text(&*format))
        })
        .set("NumberFormatLocal(Value)", |call, this| set_number_format(call, &*this.formatted()))
        .get("HorizontalAlignment As Variant", |_, this| {
            get(&*this.formatted(), |style| style.alignment.horizontal, |value| number_of(&HORIZONTAL, value))
        })
        .set("HorizontalAlignment(Value)", |call, this| {
            let horizontal = Some(of_number(&HORIZONTAL, call.long(0)?)?);
            this.formatted().change(&StyleChange { horizontal, ..Default::default() })
        })
        .get("VerticalAlignment As Variant", |_, this| {
            get(&*this.formatted(), |style| style.alignment.vertical, |value| number_of(&VERTICAL, value))
        })
        .set("VerticalAlignment(Value)", |call, this| {
            let vertical = Some(of_number(&VERTICAL, call.long(0)?)?);
            this.formatted().change(&StyleChange { vertical, ..Default::default() })
        })
        .get("WrapText As Variant", |_, this| get(&*this.formatted(), |style| style.alignment.wrap, Value::Boolean))
        .set("WrapText(Value)", |call, this| {
            let wrap = Some(call.flag(0)?);
            this.formatted().change(&StyleChange { wrap, ..Default::default() })
        })
        .get("ShrinkToFit As Variant", |_, this| get(&*this.formatted(), |style| style.alignment.shrink_to_fit, Value::Boolean))
        .set("ShrinkToFit(Value)", |call, this| {
            let shrink_to_fit = Some(call.flag(0)?);
            this.formatted().change(&StyleChange { shrink_to_fit, ..Default::default() })
        })
        .get("IndentLevel As Variant", |_, this| {
            get(&*this.formatted(), |style| style.alignment.indent, |indent| Value::Long(i32::from(indent)))
        })
        .set("IndentLevel(Value)", |call, this| {
            let indent = u8::try_from(call.long(0)?).ok().filter(|indent| *indent <= 250).ok_or_else(Fault::argument)?;
            this.formatted().change(&StyleChange { indent: Some(indent), ..Default::default() })
        })
        .get("Orientation As Variant", |_, this| {
            get(
                &*this.formatted(),
                |style| (style.alignment.is_stacked, style.alignment.rotation),
                |orientation| {
                    Value::Long(match orientation {
                        (true, _) => -4166,
                        (_, 0) => -4128,
                        (_, 90) => -4171,
                        (_, -90) => -4170,
                        (_, degrees) => i32::from(degrees),
                    })
                },
            )
        })
        .set("Orientation(Value)", |call, this| {
            let (rotation, is_stacked) = match call.long(0)? {
                -4166 => (0, true),
                -4128 => (0, false),
                -4171 => (90, false),
                -4170 => (-90, false),
                degrees @ -90..=90 => (degrees as i8, false),
                _ => return Err(failed("Unable to set the Orientation property")),
            };
            let change = StyleChange { rotation: Some(rotation), is_stacked: Some(is_stacked), ..Default::default() };
            this.formatted().change(&change)
        })
        .get("ReadingOrder As Long", |_, this| {
            get(&*this.formatted(), |style| style.alignment.reading_order, |order| number_of(&READING_ORDER, order))
        })
        .set("ReadingOrder(Value As Long)", |call, this| {
            let reading_order = Some(of_number(&READING_ORDER, call.long(0)?)?);
            this.formatted().change(&StyleChange { reading_order, ..Default::default() })
        })
        .get("AddIndent As Variant", |_, this| get(&*this.formatted(), |style| style.alignment.justify_last_line, Value::Boolean))
        .set("AddIndent(Value)", |call, _| call.flag(0).map(drop))
        .get("Locked As Variant", |_, this| get(&*this.formatted(), |style| style.protection.locked, Value::Boolean))
        .set("Locked(Value)", |call, this| {
            let locked = Some(call.flag(0)?);
            this.formatted().change(&StyleChange { locked, ..Default::default() })
        })
        .get("FormulaHidden As Variant", |_, this| get(&*this.formatted(), |style| style.protection.hidden, Value::Boolean))
        .set("FormulaHidden(Value)", |call, this| {
            let formula_hidden = Some(call.flag(0)?);
            this.formatted().change(&StyleChange { formula_hidden, ..Default::default() })
        });
}

fn set_number_format(call: &mut Call<'_>, this: &dyn Formatted) -> Outcome<()> {
    let code = call.string(0)?;
    if code.is_empty() || code.len() > 255 {
        return Err(failed("Unable to set the NumberFormat property of the Range class"));
    }
    this.change(&StyleChange { number_format: Some(code.into()), ..Default::default() })
}

pub(crate) fn add(library: &mut Library) {
    library.class::<Font>("Font", |class| {
        crate::common(class, |this| this.0.excel(), |this| this.0.parent());
        add_font(class);
    });
    library.class::<Interior>("Interior", |class| {
        crate::common(class, |this| this.0.excel(), |this| this.0.parent());
        add_interior(class);
    });
    add_gradients(library);
    library.class::<Borders>("Borders", |class| {
        crate::common(class, |this| this.of.excel(), |this| this.of.parent());
        class
            .get("Item(Index As XlBordersIndex) As Border", |call, this| {
                let side = Some(Side::of_number(call.long(0)?)?);
                Ok(Object::new(Borders { of: this.of.clone(), side }).into())
            })
            .is_default()
            .get("Count As Long", |_, _| Ok(Value::Long(6)))
            .items(|_, this| {
                let of = this.of.clone();
                let mut sides =
                    [Side::EachLeft, Side::EachRight, Side::EachTop, Side::EachBottom, Side::DiagonalDown, Side::DiagonalUp]
                        .into_iter();
                Ok(Box::new(move |_| {
                    Ok(sides.next().map(|side| Object::new(Borders { of: of.clone(), side: Some(side) }).into()))
                }))
            });
        add_border(class);
        class.get("Value As Variant", |_, this| this.get(|border| line_of(border.style).0, Value::Long));
    });
    library.class::<Borders>("Border", |class| {
        crate::common(class, |this| this.of.excel(), |this| this.of.parent());
        add_border(class);
    });
}
