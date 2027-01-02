//! The text of a shape as Excel has it: `TextFrame` and `Characters`.

use super::{markup, Shape};
use crate::format::{number_of, of_number, Formatted};
use crate::range::{characters_of, CharacterSource};
use crate::Excel;
use ferroui_drawingml::color::{DrawingColor, SchemeColor, SchemeSlot};
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::properties::ThemeContext;
use ferroui_drawingml::text::{
    Autofit, BodyProperties, CharacterProperties, TextAlignment, TextAnchor, TextBody, TextPosition, TextRange, VerticalText,
};
use ferroui_spreadsheet_core::drawing::DrawingContent;
use ferroui_spreadsheet_core::style::{CellStyle, Color, Palette, StyleChange};
use ferroui_spreadsheet_core::Workbook;
use ferroui_visualbasic_host::drawing::{DrawnObject, TextRange2};
use ferroui_visualbasic_runtime::{CallKind, Fault, HostObject, Library, Object, Outcome, Value};
use std::rc::Rc;
use std::sync::Arc;

/// `TextFrame`
pub(super) struct TextFrame(pub Shape);

impl HostObject for TextFrame {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "TextFrame")
    }
}

/// A color of a cell for a drawing.
pub(crate) fn drawing_color(color: Color, workbook: &Workbook) -> DrawingColor {
    const SLOTS: [SchemeSlot; 12] = [
        SchemeSlot::Light1,
        SchemeSlot::Dark1,
        SchemeSlot::Light2,
        SchemeSlot::Dark2,
        SchemeSlot::Accent1,
        SchemeSlot::Accent2,
        SchemeSlot::Accent3,
        SchemeSlot::Accent4,
        SchemeSlot::Accent5,
        SchemeSlot::Accent6,
        SchemeSlot::Hyperlink,
        SchemeSlot::FollowedHyperlink,
    ];
    match color {
        Color::Automatic => DrawingColor::scheme(SchemeColor::Slot(SchemeSlot::Dark1)),
        Color::Theme { index, tint } if tint.0 == 0.0 && usize::from(index) < SLOTS.len() => {
            DrawingColor::scheme(SchemeColor::Slot(SLOTS[usize::from(index)]))
        }
        color => DrawingColor::rgb(workbook.palette.resolve(color).unwrap_or(0) & 0xFF_FFFF),
    }
}

/// Characters of a drawing as the font of a cell.
pub(crate) fn cell_style(characters: &CharacterProperties, of: &dyn DrawnObject) -> Outcome<CellStyle> {
    let (theme, map) = of.theme()?;
    let mut style = CellStyle::default();
    style.font = markup::font_of(characters, (&theme.fonts.major.latin, &theme.fonts.minor.latin), style.font);
    if let Some(Fill::Solid(color)) = &characters.fill {
        let context = ThemeContext { theme: &theme, map: &map };
        style.font.color = Color::rgb(color.resolve(&context.colors(None)).to_color().to_uint32() & 0xFF_FFFF);
    }
    Ok(style)
}

impl CharacterSource for Shape {
    fn excel(&self) -> &Excel {
        &self.place.excel
    }

    fn parent(&self) -> Object {
        Object::new(self.clone())
    }

    fn text(&self) -> Outcome<String> {
        CharacterSource::text(&self.drawn())
    }

    fn replace(&self, start: usize, length: Option<usize>, new: &str) -> Outcome<()> {
        self.drawn().replace(start, length, new)
    }

    fn font(&self, start: usize, length: Option<usize>) -> Rc<dyn Formatted> {
        if self.drawing().is_ok_and(|drawing| matches!(drawing.content, DrawingContent::Control(_))) {
            return Rc::new(ControlFont(self.clone()));
        }
        CharacterSource::font(&self.drawn(), start, length)
    }
}

/// The place of characters, where the end of a line counts as one.
pub(crate) fn range_in(body: &TextBody, start: usize, length: Option<usize>) -> TextRange {
    let text = body.text();
    let units = |count: usize| text.chars().take(count).map(char::len_utf16).sum::<usize>();
    let position = |mut at: usize| {
        for (index, paragraph) in body.paragraphs.iter().enumerate() {
            if at <= paragraph.len() || index + 1 == body.paragraphs.len() {
                return TextPosition::new(index, at.min(paragraph.len()));
            }
            at -= paragraph.len() + 1;
        }
        TextPosition::default()
    };
    let end = length.map_or(usize::MAX, |length| start.saturating_add(length));
    TextRange::new(position(units(start)), position(units(end)))
}

/// The font of a form control, which has one for all its text.
struct ControlFont(Shape);

impl Formatted for ControlFont {
    fn excel(&self) -> &Excel {
        &self.0.place.excel
    }

    fn parent(&self) -> Object {
        Object::new(self.0.clone())
    }

    fn styles(&self) -> Outcome<Vec<Arc<CellStyle>>> {
        let DrawingContent::Control(control) = &self.0.drawing()?.content else { return Ok(Vec::new()) };
        Ok(vec![Arc::new(CellStyle { font: control.font.clone(), ..CellStyle::default() })])
    }

    fn palette(&self) -> Outcome<Arc<Palette>> {
        self.0.place.read(|workbook, _| workbook.palette.clone())
    }

    fn change(&self, change: &StyleChange) -> Outcome<()> {
        let (id, place) = (self.0.id()?, &self.0.place);
        place.excel.write(&place.book, |workbook| {
            workbook.change_controls(place.id, &[id], |control| {
                let mut style = CellStyle { font: control.font.clone(), ..CellStyle::default() };
                change.apply(&mut style);
                control.font = style.font;
            })
        })
    }
}

/// `xlHAlign…` and `xlVAlign…` for texts of shapes.
pub(crate) const ALIGNMENTS: [(TextAlignment, i32); 5] = [
    (TextAlignment::Left, -4131),
    (TextAlignment::Center, -4108),
    (TextAlignment::Right, -4152),
    (TextAlignment::Justify, -4130),
    (TextAlignment::Distribute, -4117),
];
const ANCHORS: [(TextAnchor, i32); 5] = [
    (TextAnchor::Top, -4160),
    (TextAnchor::Center, -4108),
    (TextAnchor::Bottom, -4107),
    (TextAnchor::Justify, -4130),
    (TextAnchor::Distribute, -4117),
];

impl TextFrame {
    fn body(&self) -> Outcome<Arc<BodyProperties>> {
        Ok(DrawnObject::text(&self.0)?.properties)
    }

    fn change(&self, change: impl Fn(&mut BodyProperties)) -> Outcome<()> {
        self.0.change_text(&mut |body| change(Arc::make_mut(&mut body.properties)))
    }
}

const USUAL_MARGINS: [i64; 4] = [91_440, 45_720, 91_440, 45_720];

pub(super) fn add(library: &mut Library) {
    fn excel(this: &TextFrame) -> &Excel {
        &this.0.place.excel
    }
    library.class::<TextFrame>("TextFrame", |class| {
        crate::common(class, excel, |this| Object::new(this.0.clone()));
        type Margin = (&'static str, fn(&mut BodyProperties) -> &mut Option<i64>);
        const MARGINS: [Margin; 4] = [
            ("MarginLeft", |body| &mut body.left),
            ("MarginTop", |body| &mut body.top),
            ("MarginRight", |body| &mut body.right),
            ("MarginBottom", |body| &mut body.bottom),
        ];
        fn this(call: &ferroui_visualbasic_runtime::Call<'_>) -> Outcome<TextFrame> {
            let own = call.this.as_ref().and_then(|this| this.downcast::<TextFrame>());
            Ok(TextFrame(own.ok_or_else(|| Fault::error(91))?.0.clone()))
        }
        for ((name, field), usual) in MARGINS.into_iter().zip(USUAL_MARGINS) {
            class.member(CallKind::Get, format!("{name} As Single"), move |call| {
                let mut body = BodyProperties::clone(&*this(call)?.body()?);
                Ok(super::single(field(&mut body).unwrap_or(usual) as f64 / super::place::EMU_PER_POINT))
            });
            class.member(CallKind::Let, format!("{name}(Value As Single)"), move |call| {
                let margin = (call.number(0)? * super::place::EMU_PER_POINT).round() as i64;
                this(call)?.change(|body| *field(body) = Some(margin)).map(|()| Value::Empty)
            });
        }
        class
            .get("Characters([Start], [Length]) As Characters", |call, this| characters_of(call, Rc::new(this.0.clone())))
            .get("HorizontalAlignment As XlHAlign", |_, this| {
                let all = TextRange2::all(Rc::new(this.0.clone()));
                let side = DrawnObject::text(all.object().as_ref())?.paragraphs.first().and_then(|own| own.properties.alignment);
                Ok(number_of(&ALIGNMENTS, side.unwrap_or(TextAlignment::Left)))
            })
            .set("HorizontalAlignment(Value As XlHAlign)", |call, this| {
                let side = of_number(&ALIGNMENTS, call.long(0)?)?;
                TextRange2::all(Rc::new(this.0.clone())).change_paragraphs(|own| own.alignment = Some(side))
            })
            .get("VerticalAlignment As XlVAlign", |_, this| Ok(number_of(&ANCHORS, this.body()?.anchor())))
            .set("VerticalAlignment(Value As XlVAlign)", |call, this| {
                let anchor = of_number(&ANCHORS, call.long(0)?)?;
                this.change(|body| body.anchor = Some(anchor))
            })
            .get("AutoSize As Boolean", |_, this| Ok(Value::Boolean(this.body()?.autofit == Some(Autofit::Shape))))
            .set("AutoSize(Value As Boolean)", |call, this| {
                let fits = call.flag(0)?;
                this.change(|body| body.autofit = Some(if fits { Autofit::Shape } else { Autofit::None }))
            })
            .get("AutoMargins As Boolean", |_, this| {
                let body = this.body()?;
                Ok(Value::Boolean([body.left, body.top, body.right, body.bottom].iter().all(Option::is_none)))
            })
            .set("AutoMargins(Value As Boolean)", |call, this| {
                if call.flag(0)? {
                    this.change(|body| (body.left, body.top, body.right, body.bottom) = (None, None, None, None))?;
                }
                Ok(())
            })
            .get("Orientation As Long", |_, this| {
                Ok(Value::Long(match this.body()?.vertical() {
                    VerticalText::Rotated270 => 2,
                    VerticalText::Rotated90 => 3,
                    VerticalText::EastAsian | VerticalText::Mongolian => 4,
                    VerticalText::Stacked | VerticalText::StackedRightToLeft => 5,
                    VerticalText::Horizontal => 1,
                }))
            })
            .set("Orientation(Value As Long)", |call, this| {
                let direction = match call.long(0)? {
                    1 => VerticalText::Horizontal,
                    2 => VerticalText::Rotated270,
                    3 => VerticalText::Rotated90,
                    4 => VerticalText::EastAsian,
                    5 => VerticalText::Stacked,
                    _ => return Err(Fault::argument()),
                };
                this.change(|body| body.vertical = Some(direction))
            });
        crate::keep(
            class,
            &[
                ("ReadingOrder", "Long", -5002),
                ("HorizontalOverflow", "XlOartHorizontalOverflow", 0),
                ("VerticalOverflow", "XlOartVerticalOverflow", 0),
            ],
            |call| Ok(excel(&this(call)?).clone()),
        );
    });
}
