//! `LineFormat`

use super::color::{set_transparency, transparency_of};
use super::fill::part_of_one;
use super::{emu, line_of, points, state, ColorFormat, DrawnObject};
use ferroui_drawingml::color::DrawingColor;
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::line::{ArrowKind, ArrowSize, CompoundLine, DashKind, Line, LineDash, LineEnd, PenAlignment};
use ferroui_visualbasic_runtime::{CallKind, Fault, HostObject, Library, Object, Outcome, Value};
use std::rc::Rc;
use std::sync::Arc;

/// How a line is drawn.
pub struct LineFormat(pub Rc<dyn DrawnObject>);

impl HostObject for LineFormat {
    fn class(&self) -> (&'static str, &'static str) {
        (self.0.library(), "LineFormat")
    }
}

/// A line that does not say how wide it is, in EMU.
const USUAL_WIDTH: i64 = 9_525;

const DASHES: [(DashKind, i32); 11] = [
    (DashKind::Solid, 1),
    (DashKind::SystemDash, 10),
    (DashKind::SystemDot, 11),
    (DashKind::Dash, 4),
    (DashKind::DashDot, 5),
    (DashKind::SystemDashDotDot, 6),
    (DashKind::LongDash, 7),
    (DashKind::LongDashDot, 8),
    (DashKind::LongDashDotDot, 9),
    (DashKind::SystemDashDot, 12),
    (DashKind::Dot, 3),
];

const STYLES: [(CompoundLine, i32); 5] = [
    (CompoundLine::Single, 1),
    (CompoundLine::Double, 2),
    (CompoundLine::ThinThick, 3),
    (CompoundLine::ThickThin, 4),
    (CompoundLine::Triple, 5),
];

const ARROWS: [(ArrowKind, i32); 6] = [
    (ArrowKind::None, 1),
    (ArrowKind::Triangle, 2),
    (ArrowKind::Arrow, 3),
    (ArrowKind::Stealth, 4),
    (ArrowKind::Diamond, 5),
    (ArrowKind::Oval, 6),
];

const SIZES: [(ArrowSize, i32); 3] = [(ArrowSize::Small, 1), (ArrowSize::Medium, 2), (ArrowSize::Large, 3)];

fn number<T: PartialEq>(table: &[(T, i32)], value: &T) -> Value {
    Value::Long(table.iter().find(|known| known.0 == *value).map_or(-2, |known| known.1))
}

fn value<T: Copy>(table: &[(T, i32)], number: i32) -> Outcome<T> {
    table.iter().find(|known| known.1 == number).map(|known| known.0).ok_or_else(Fault::argument)
}

/// Changes what the line says itself. What the style of the shape says stays there.
pub(super) fn change_line(object: &dyn DrawnObject, change: impl Fn(&mut Line)) -> Outcome<()> {
    object.change(&mut |own| {
        let mut line = own.line.as_deref().cloned().unwrap_or_default();
        change(&mut line);
        own.line = Some(Arc::new(line));
    })
}

fn color_of(line: &Line) -> Option<DrawingColor> {
    match line.fill.as_ref()? {
        Fill::Solid(color) => Some(color.clone()),
        Fill::Gradient(own) => own.stops.first().map(|stop| stop.color.clone()),
        Fill::Pattern(own) => Some(own.foreground.clone()),
        Fill::None | Fill::Picture(_) | Fill::Group => None,
    }
}

impl LineFormat {
    fn end(&self, is_head: bool) -> Outcome<LineEnd> {
        let line = line_of(&*self.0)?;
        Ok(if is_head { line.head } else { line.tail }.unwrap_or_else(|| LineEnd::new(ArrowKind::None)))
    }

    fn change_end(&self, is_head: bool, change: impl FnOnce(&mut LineEnd)) -> Outcome<()> {
        let mut end = self.end(is_head)?;
        change(&mut end);
        change_line(&*self.0, |line| *(if is_head { &mut line.head } else { &mut line.tail }) = Some(end))
    }
}

pub(super) fn add(library: &mut Library) {
    library.class::<LineFormat>("LineFormat", |class| {
        super::common(class, |this| &this.0);
        class
            .get("Visible As Long", |_, this| Ok(state(line_of(&*this.0)?.is_visible())))
            .set("Visible(Value As Long)", |call, this| {
                let (is_shown, was_shown) = (call.flag(0)?, line_of(&*this.0)?.is_visible());
                match (is_shown, was_shown) {
                    (false, true) => change_line(&*this.0, |line| line.fill = Some(Fill::None)),
                    (true, false) => change_line(&*this.0, |line| line.fill = Some(Fill::Solid(DrawingColor::rgb(0)))),
                    _ => Ok(()),
                }
            })
            .get("ForeColor As ColorFormat", |_, this| {
                let write = |object: &dyn DrawnObject, color: DrawingColor| {
                    change_line(object, |line| line.fill = Some(Fill::Solid(color.clone())))
                };
                Ok(Object::new(ColorFormat::new(&this.0, |object| Ok(color_of(&line_of(object)?)), write)).into())
            })
            .get("BackColor As ColorFormat", |_, this| {
                let read = |object: &dyn DrawnObject| match line_of(object)?.fill {
                    Some(Fill::Pattern(own)) => Ok(Some(own.background)),
                    _ => Ok(Some(DrawingColor::rgb(0xFF_FFFF))),
                };
                let write = |object: &dyn DrawnObject, color: DrawingColor| {
                    change_line(object, |line| {
                        if let Some(Fill::Pattern(own)) = &mut line.fill {
                            own.background = color.clone();
                        }
                    })
                };
                Ok(Object::new(ColorFormat::new(&this.0, read, write)).into())
            })
            .get("Transparency As Single", |_, this| {
                Ok(Value::Single(color_of(&line_of(&*this.0)?).as_ref().map_or(0.0, transparency_of) as f32))
            })
            .set("Transparency(Value As Single)", |call, this| {
                let value = part_of_one(call, 0)?;
                let Some(mut color) = color_of(&line_of(&*this.0)?) else { return Ok(()) };
                set_transparency(&mut color, value);
                change_line(&*this.0, |line| line.fill = Some(Fill::Solid(color.clone())))
            })
            .get("Weight As Single", |_, this| Ok(points(line_of(&*this.0)?.width.unwrap_or(USUAL_WIDTH))))
            .set("Weight(Value As Single)", |call, this| {
                let width = call.number(0)?;
                if !(0.0..=1_584.0).contains(&width) {
                    return Err(Fault::application("The specified value is out of range."));
                }
                change_line(&*this.0, |line| line.width = Some(emu(width)))?;
                // A line that was not seen is now.
                match line_of(&*this.0)?.is_visible() {
                    true => Ok(()),
                    false => change_line(&*this.0, |line| line.fill = Some(Fill::Solid(DrawingColor::rgb(0)))),
                }
            })
            .get("DashStyle As Long", |_, this| {
                let line = line_of(&*this.0)?;
                Ok(match (line.dash, line.cap) {
                    (Some(LineDash::Preset(DashKind::SystemDot)), Some(ferroui_drawingml::line::LineCap::Round)) => {
                        Value::Long(3)
                    }
                    (Some(LineDash::Preset(DashKind::SystemDot)), _) => Value::Long(2),
                    (Some(LineDash::Preset(kind)), _) => number(&DASHES, &kind),
                    (Some(LineDash::Custom(_)), _) => Value::Long(-2),
                    (None, _) => Value::Long(1),
                })
            })
            .set("DashStyle(Value As Long)", |call, this| {
                let style = call.long(0)?;
                // Dots are short dashes, round ones with round ends.
                let kind = if style == 2 || style == 3 { DashKind::SystemDot } else { value(&DASHES, style)? };
                change_line(&*this.0, |line| {
                    line.dash = Some(LineDash::Preset(kind));
                    if style == 3 {
                        line.cap = Some(ferroui_drawingml::line::LineCap::Round);
                    } else if style == 2 {
                        line.cap = None;
                    }
                })
            })
            .get("Style As Long", |_, this| Ok(number(&STYLES, &line_of(&*this.0)?.compound.unwrap_or(CompoundLine::Single))))
            .set("Style(Value As Long)", |call, this| {
                let style = value(&STYLES, call.long(0)?)?;
                change_line(&*this.0, |line| line.compound = Some(style))
            })
            .get("InsetPen As Long", |_, this| Ok(state(line_of(&*this.0)?.alignment == Some(PenAlignment::Inside))))
            .set("InsetPen(Value As Long)", |call, this| {
                let side = if call.flag(0)? { PenAlignment::Inside } else { PenAlignment::Center };
                change_line(&*this.0, |line| line.alignment = Some(side))
            });
        for (name, is_head) in [("Begin", true), ("End", false)] {
            class.member(CallKind::Get, format!("{name}ArrowheadStyle As Long"), move |call| {
                Ok(number(&ARROWS, &super::this::<LineFormat>(call.this.as_ref())?.end(is_head)?.kind))
            });
            class.member(CallKind::Let, format!("{name}ArrowheadStyle(Value As Long)"), move |call| {
                let kind = value(&ARROWS, call.long(0)?)?;
                let this = super::this::<LineFormat>(call.this.as_ref())?;
                this.change_end(is_head, |end| end.kind = kind).map(|()| Value::Empty)
            });
            class.member(CallKind::Get, format!("{name}ArrowheadLength As Long"), move |call| {
                Ok(number(&SIZES, &super::this::<LineFormat>(call.this.as_ref())?.end(is_head)?.length))
            });
            class.member(CallKind::Let, format!("{name}ArrowheadLength(Value As Long)"), move |call| {
                let size = value(&SIZES, call.long(0)?)?;
                let this = super::this::<LineFormat>(call.this.as_ref())?;
                this.change_end(is_head, |end| end.length = size).map(|()| Value::Empty)
            });
            class.member(CallKind::Get, format!("{name}ArrowheadWidth As Long"), move |call| {
                Ok(number(&SIZES, &super::this::<LineFormat>(call.this.as_ref())?.end(is_head)?.width))
            });
            class.member(CallKind::Let, format!("{name}ArrowheadWidth(Value As Long)"), move |call| {
                let size = value(&SIZES, call.long(0)?)?;
                let this = super::this::<LineFormat>(call.this.as_ref())?;
                this.change_end(is_head, |end| end.width = size).map(|()| Value::Empty)
            });
        }
    });
}
