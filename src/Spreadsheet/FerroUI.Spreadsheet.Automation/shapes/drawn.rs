//! The looks and texts of what is drawn, as those of cells: `Font`, `Interior`, `Border` and
//! `Characters` of shapes and of the parts of charts.

use super::markup;
use super::text::{cell_style, drawing_color, range_in};
use crate::format::{Borders, Font, Formatted, Interior, Side};
use crate::range::CharacterSource;
use crate::sheets::SheetPlace;
use crate::Excel;
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::line::{DashKind, Line, LineDash};
use ferroui_drawingml::properties::{Appearance, ThemeContext};
use ferroui_drawingml::text::CharacterProperties;
use ferroui_spreadsheet_core::style::{
    Border, BorderStyle, CellStyle, Color, Fill as CellFill, Palette, PatternType, StyleChange,
};
use ferroui_visualbasic_host::drawing::DrawnObject;
use ferroui_visualbasic_runtime::{Object, Outcome};
use std::rc::Rc;
use std::sync::Arc;

/// Something that is drawn on a sheet.
#[derive(Clone)]
pub(crate) struct Drawn {
    pub place: SheetPlace,
    pub of: Rc<dyn DrawnObject>,
}

/// Some characters of it.
struct DrawnFont {
    of: Drawn,
    start: usize,
    length: Option<usize>,
}

/// All of it, with its area and its line.
struct DrawnLook {
    of: Drawn,
    /// The object that the looks belong to.
    parent: Object,
}

/// The widths of lines in points and the borders of cells that look like them.
const WEIGHTS: [(f64, f64, [BorderStyle; 5]); 4] = {
    use BorderStyle as B;
    [
        (0.25, 0.5, [B::Hair, B::Dotted, B::Dashed, B::DashDot, B::DashDotDot]),
        (0.75, 1.5, [B::Thin, B::Dotted, B::Dashed, B::DashDot, B::DashDotDot]),
        (2.0, 2.5, [B::Medium, B::Dotted, B::MediumDashed, B::MediumDashDot, B::MediumDashDotDot]),
        (3.0, f64::MAX, [B::Thick, B::Dotted, B::MediumDashed, B::MediumDashDot, B::MediumDashDotDot]),
    ]
};

/// The dashes in the order of [`WEIGHTS`].
const DASHES: [&[DashKind]; 5] = [
    &[DashKind::Solid],
    &[DashKind::SystemDot, DashKind::Dot],
    &[DashKind::Dash, DashKind::LongDash, DashKind::SystemDash],
    &[DashKind::DashDot, DashKind::LongDashDot, DashKind::SystemDashDot],
    &[DashKind::LongDashDotDot, DashKind::SystemDashDotDot],
];

/// The border of a cell for a line with this color.
fn border_of(line: &Line, color: Color) -> Border {
    let width = line.width.unwrap_or(Line::DEFAULT_WIDTH) as f64 / 12_700.0;
    let dash = match &line.dash {
        Some(LineDash::Preset(kind)) => DASHES.iter().position(|kinds| kinds.contains(kind)).unwrap_or(0),
        Some(LineDash::Custom(_)) => 2,
        None => 0,
    };
    let styles = WEIGHTS.iter().find(|own| width < own.1).map_or(&WEIGHTS[3].2, |own| &own.2);
    Border::new(styles[dash], color)
}

/// Gives a line the look of the border of a cell. The ends of the line stay.
fn change_line(line: &mut Line, old: Border, new: Border, color: impl FnOnce(Color) -> ferroui_drawingml::color::DrawingColor) {
    if new.is_none() {
        line.fill = Some(Fill::None);
        return;
    }
    if old.style != new.style {
        let found = WEIGHTS.iter().find_map(|own| Some((own.0, own.2.iter().position(|style| *style == new.style)?)));
        let (width, dash) = found.unwrap_or((0.75, 0));
        line.width = Some((width * 12_700.0) as i64);
        line.dash = Some(LineDash::Preset(DASHES[dash][0]));
    }
    if old.color != new.color || old.is_none() {
        line.fill = Some(Fill::Solid(color(new.color)));
    }
}

impl Drawn {
    pub fn font(&self) -> Object {
        Object::new(Font(self.look(self.of.parent())))
    }

    pub fn interior(&self) -> Object {
        Object::new(Interior(self.look(self.of.parent())))
    }

    pub fn border(&self) -> Object {
        Object::new(Borders { of: self.look(self.of.parent()), side: Some(Side::Left) })
    }

    /// All looks, for an object that the shape is known as.
    pub fn look(&self, parent: Object) -> Rc<dyn Formatted> {
        Rc::new(DrawnLook { of: self.clone(), parent })
    }

    fn palette(&self) -> Outcome<Arc<Palette>> {
        self.place.read(|workbook, _| workbook.palette.clone())
    }

    fn drawing_color(&self, color: Color) -> Outcome<ferroui_drawingml::color::DrawingColor> {
        self.place.read(|workbook, _| drawing_color(color, workbook))
    }
}

impl CharacterSource for Drawn {
    fn excel(&self) -> &Excel {
        &self.place.excel
    }

    fn parent(&self) -> Object {
        self.of.parent()
    }

    fn text(&self) -> Outcome<String> {
        // Lines are as in a cell here, and not as in the other applications.
        Ok(self.of.text()?.text())
    }

    fn replace(&self, start: usize, length: Option<usize>, new: &str) -> Outcome<()> {
        self.of.change_text(&mut |body| {
            let range = range_in(body, start, length);
            let look = body.characters_in(range).first().map(|first| first.2.clone());
            let at = if range.is_empty() { range.start } else { body.delete(range) };
            body.insert(at, new, look);
        })
    }

    fn font(&self, start: usize, length: Option<usize>) -> Rc<dyn Formatted> {
        Rc::new(DrawnFont { of: self.clone(), start, length })
    }
}

impl Formatted for DrawnFont {
    fn excel(&self) -> &Excel {
        &self.of.place.excel
    }

    fn parent(&self) -> Object {
        self.of.of.parent()
    }

    fn styles(&self) -> Outcome<Vec<Arc<CellStyle>>> {
        let of = &*self.of.of;
        let (body, usual) = (of.text()?, of.usual_characters()?);
        let mut styles: Vec<Arc<CellStyle>> = Vec::new();
        for (_, _, own) in body.characters_in(range_in(&body, self.start, self.length)) {
            let mut characters = CharacterProperties::clone(&own);
            characters.inherit(&usual);
            let style = Arc::new(cell_style(&characters, of)?);
            if !styles.contains(&style) {
                styles.push(style);
            }
        }
        Ok(styles)
    }

    fn palette(&self) -> Outcome<Arc<Palette>> {
        self.of.palette()
    }

    fn change(&self, change: &StyleChange) -> Outcome<()> {
        let color = change.font_color.map(|color| self.of.drawing_color(color)).transpose()?;
        let change = markup::CharacterChange { change, color };
        self.of.of.change_text(&mut |body| {
            let range = range_in(body, self.start, self.length);
            body.change_characters(range, |own| change.apply(own));
        })
    }
}

impl Formatted for DrawnLook {
    fn excel(&self) -> &Excel {
        &self.of.place.excel
    }

    fn parent(&self) -> Object {
        self.parent.clone()
    }

    fn styles(&self) -> Outcome<Vec<Arc<CellStyle>>> {
        let of = &*self.of.of;
        let fonts = CharacterSource::font(&self.of, 0, None).styles().unwrap_or_default();
        let ((properties, style), (theme, map)) = (of.properties()?, of.theme()?);
        let context = ThemeContext { theme: &theme, map: &map };
        let look = Appearance::resolve(&[&properties], style.as_ref(), None, context);
        let color_of = |fill: &Fill, placeholder| match fill {
            Fill::Solid(color) => {
                Some(Color::rgb(color.resolve(&context.colors(placeholder)).to_color().to_uint32() & 0xFF_FFFF))
            }
            _ => None,
        };
        let fill = look.fill.and_then(|fill| color_of(&fill.value, fill.placeholder));
        let border = look.line.and_then(|line| {
            let color = color_of(line.value.fill.as_ref()?, line.placeholder)?;
            Some(border_of(&line.value, color))
        });
        let style = |font: Option<&Arc<CellStyle>>| {
            let mut own = font.map(|font| CellStyle::clone(font)).unwrap_or_default();
            if let Some(color) = fill {
                own.fill = CellFill::solid(color);
            }
            let border = border.unwrap_or_default();
            (own.borders.left, own.borders.right, own.borders.top, own.borders.bottom) = (border, border, border, border);
            Arc::new(own)
        };
        if fonts.is_empty() {
            return Ok(vec![style(None)]);
        }
        Ok(fonts.iter().map(|font| style(Some(font))).collect())
    }

    fn palette(&self) -> Outcome<Arc<Palette>> {
        self.of.palette()
    }

    fn change(&self, change: &StyleChange) -> Outcome<()> {
        let of = &*self.of.of;
        let fill = match &change.fill {
            Some(CellFill::Pattern { pattern: PatternType::None, .. }) => Some(Fill::None),
            Some(CellFill::Pattern { foreground, .. }) => Some(Fill::Solid(self.of.drawing_color(*foreground)?)),
            _ => None,
        };
        if let Some(fill) = fill {
            of.change(&mut |own| own.fill = Some(fill.clone()))?;
        }
        if let Some(border) = change.left {
            let old = self.borders(Side::Left)?.first().copied().unwrap_or_default();
            let color = self.of.drawing_color(border.color)?;
            of.change(&mut |own| {
                change_line(Arc::make_mut(own.line.get_or_insert_default()), old, border, |_| color.clone());
            })?;
        }
        let characters = markup::CharacterChange { change, color: None };
        if !characters.is_empty() || change.font_color.is_some() {
            CharacterSource::font(&self.of, 0, None).change(change)?;
        }
        Ok(())
    }
}
