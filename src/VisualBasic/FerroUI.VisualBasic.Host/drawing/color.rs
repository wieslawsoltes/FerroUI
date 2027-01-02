//! `ColorFormat`

use super::{state, DrawnObject};
use ferroui_drawingml::color::{ColorBase, ColorContext, DrawingColor, SchemeColor, SchemeSlot, TransformKind};
use ferroui_visualbasic_runtime::{Fault, HostObject, Library, Outcome, Value};
use std::rc::Rc;

type ReadColor = Rc<dyn Fn(&dyn DrawnObject) -> Outcome<Option<DrawingColor>>>;
type WriteColor = Rc<dyn Fn(&dyn DrawnObject, DrawingColor) -> Outcome<()>>;

/// A color of something: of its fill, its line, its text.
#[derive(Clone)]
pub struct ColorFormat {
    of: Rc<dyn DrawnObject>,
    read: ReadColor,
    write: WriteColor,
}

impl HostObject for ColorFormat {
    fn class(&self) -> (&'static str, &'static str) {
        (self.of.library(), "ColorFormat")
    }
}

/// The color that a number of Visual Basic stands for, as `0xRRGGBB`.
pub const fn rgb_of_number(number: i32) -> u32 {
    let number = number as u32;
    (number & 0xFF) << 16 | number & 0xFF00 | (number >> 16) & 0xFF
}

/// The number that Visual Basic has for the color `0xRRGGBB`.
pub const fn color_number(rgb: u32) -> i32 {
    rgb_of_number(rgb as i32) as i32
}

/// The colors of `MsoThemeColorIndex`, from 1.
const THEME: [SchemeColor; 16] = [
    SchemeColor::Slot(SchemeSlot::Dark1),
    SchemeColor::Slot(SchemeSlot::Light1),
    SchemeColor::Slot(SchemeSlot::Dark2),
    SchemeColor::Slot(SchemeSlot::Light2),
    SchemeColor::Slot(SchemeSlot::Accent1),
    SchemeColor::Slot(SchemeSlot::Accent2),
    SchemeColor::Slot(SchemeSlot::Accent3),
    SchemeColor::Slot(SchemeSlot::Accent4),
    SchemeColor::Slot(SchemeSlot::Accent5),
    SchemeColor::Slot(SchemeSlot::Accent6),
    SchemeColor::Slot(SchemeSlot::Hyperlink),
    SchemeColor::Slot(SchemeSlot::FollowedHyperlink),
    SchemeColor::Text1,
    SchemeColor::Background1,
    SchemeColor::Text2,
    SchemeColor::Background2,
];

/// How much a color lets through, from 0 to 1.
pub(super) fn transparency_of(color: &DrawingColor) -> f64 {
    let alpha = color.transforms.iter().find(|transform| transform.kind == TransformKind::Alpha);
    alpha.map_or(0.0, |alpha| 1.0 - f64::from(alpha.value) / 100_000.0)
}

pub(super) fn set_transparency(color: &mut DrawingColor, value: f64) {
    color.transforms.retain(|transform| transform.kind != TransformKind::Alpha);
    if value > 0.0 {
        let alpha = ((1.0 - value.min(1.0)) * 100_000.0).round() as i32;
        *color = color.clone().with(TransformKind::Alpha, alpha);
    }
}

impl ColorFormat {
    /// A color of an object, with what reads and what writes it.
    pub fn new(
        of: &Rc<dyn DrawnObject>,
        read: impl Fn(&dyn DrawnObject) -> Outcome<Option<DrawingColor>> + 'static,
        write: impl Fn(&dyn DrawnObject, DrawingColor) -> Outcome<()> + 'static,
    ) -> Self {
        Self { of: of.clone(), read: Rc::new(read), write: Rc::new(write) }
    }

    fn color(&self) -> Outcome<DrawingColor> {
        Ok((self.read)(&*self.of)?.unwrap_or_else(|| DrawingColor::rgb(0)))
    }

    /// Gives it another color, which lets as much through as the old one.
    fn set(&self, mut color: DrawingColor) -> Outcome<()> {
        set_transparency(&mut color, transparency_of(&self.color()?));
        (self.write)(&*self.of, color)
    }

    /// What is seen, as `0xRRGGBB`.
    fn rgb(&self) -> Outcome<u32> {
        let (theme, map) = self.of.theme()?;
        let context = ColorContext { scheme: &theme.colors, map: &map, placeholder: None };
        Ok(self.color()?.resolve(&context).to_color().to_uint32() & 0xFF_FFFF)
    }

    fn part(&self, kind: TransformKind) -> Outcome<Option<f64>> {
        let color = self.color()?;
        let part = color.transforms.iter().find(|transform| transform.kind == kind);
        Ok(part.map(|transform| f64::from(transform.value) / 100_000.0))
    }
}

/// From -1 (black) to 1 (white).
fn amount(value: f64) -> Outcome<f64> {
    (-1.0..=1.0).contains(&value).then_some(value).ok_or_else(|| Fault::application("The specified value is out of range."))
}

pub(super) fn add(library: &mut Library) {
    library.class::<ColorFormat>("ColorFormat", |class| {
        super::common(class, |this| &this.of);
        class
            .get("RGB As Long", |_, this| Ok(Value::Long(color_number(this.rgb()?))))
            .is_default()
            .set("RGB(Value As Long)", |call, this| this.set(DrawingColor::rgb(rgb_of_number(call.long(0)?))))
            .get("Type As Long", |_, this| {
                Ok(Value::Long(if matches!(this.color()?.base, ColorBase::Scheme(_)) { 2 } else { 1 }))
            })
            .get("ObjectThemeColor As Long", |_, this| {
                Ok(Value::Long(match this.color()?.base {
                    ColorBase::Scheme(color) => THEME.iter().position(|known| *known == color).map_or(0, |at| at as i32 + 1),
                    _ => 0,
                }))
            })
            .set("ObjectThemeColor(Value As Long)", |call, this| {
                let at = usize::try_from(call.long(0)? - 1).map_err(|_| Fault::argument())?;
                this.set(DrawingColor::scheme(*THEME.get(at).ok_or_else(Fault::argument)?))
            })
            .get("SchemeColor As Long", |_, this| {
                if let ColorBase::Scheme(color) = this.color()?.base {
                    if let Some(index) = (1..=8).find(|index| this.of.numbered_color(*index) == Some(color)) {
                        return Ok(Value::Long(index));
                    }
                }
                let rgb = this.rgb()?;
                Ok(Value::Long((0..=80).find(|index| this.of.indexed_color(*index) == Some(rgb)).unwrap_or(0)))
            })
            .set("SchemeColor(Value As Long)", |call, this| {
                let index = call.long(0)?;
                if let Some(color) = this.of.numbered_color(index) {
                    return this.set(DrawingColor::scheme(color));
                }
                let rgb = this.of.indexed_color(index).ok_or_else(Fault::argument)?;
                this.set(DrawingColor::rgb(rgb))
            })
            .get("Brightness As Single", |_, this| {
                let (modulation, offset) =
                    (this.part(TransformKind::LuminanceModulation)?, this.part(TransformKind::LuminanceOffset)?);
                Ok(Value::Single(match (modulation, offset) {
                    (_, Some(offset)) => offset as f32,
                    (Some(modulation), None) => (modulation - 1.0) as f32,
                    (None, None) => 0.0,
                }))
            })
            .set("Brightness(Value As Single)", |call, this| {
                let value = amount(call.number(0)?)?;
                let mut color = this.color()?;
                color.transforms.retain(|transform| {
                    !matches!(transform.kind, TransformKind::LuminanceModulation | TransformKind::LuminanceOffset)
                });
                let part = |value: f64| (value * 100_000.0).round() as i32;
                if value != 0.0 {
                    color = color.with(TransformKind::LuminanceModulation, part(1.0 - value.abs()));
                }
                if value > 0.0 {
                    color = color.with(TransformKind::LuminanceOffset, part(value));
                }
                this.set(color)
            })
            .get("TintAndShade As Single", |_, this| {
                let (tint, shade) = (this.part(TransformKind::Tint)?, this.part(TransformKind::Shade)?);
                Ok(Value::Single(match (tint, shade) {
                    (Some(tint), _) => (1.0 - tint) as f32,
                    (_, Some(shade)) => (shade - 1.0) as f32,
                    _ => 0.0,
                }))
            })
            .set("TintAndShade(Value As Single)", |call, this| {
                let value = amount(call.number(0)?)?;
                let mut color = this.color()?;
                color.transforms.retain(|transform| !matches!(transform.kind, TransformKind::Tint | TransformKind::Shade));
                let part = ((1.0 - value.abs()) * 100_000.0).round() as i32;
                if value != 0.0 {
                    color = color.with(if value > 0.0 { TransformKind::Tint } else { TransformKind::Shade }, part);
                }
                this.set(color)
            })
            .get("IsThemeColor As Long", |_, this| Ok(state(matches!(this.color()?.base, ColorBase::Scheme(_)))))
            .is_hidden();
    });
}
