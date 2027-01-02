//! What a sheet takes from others: placeholders from the layout and the master, text styles from
//! the master, and colors from the theme.

use super::{Background, Shape, Sheet, SheetKind, TextStyles};
use ferroui_drawingml::color::ColorMap;
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::properties::{Appearance, FontIndex, Geometry, Level, ShapeStyle, Styled, ThemeContext};
use ferroui_drawingml::table::TableStyleList;
use ferroui_drawingml::text::{BodyProperties, Bullet, CharacterProperties, ListStyle, ParagraphProperties, TextFont};
use ferroui_drawingml::theme::Theme;
use ferroui_drawingml::transform::Transform2D;
use ferroui_openxml::{Package, SmallStr};
use std::borrow::Cow;
use std::sync::Arc;

/// A sheet with the ones it is based on.
#[derive(Clone, Debug)]
pub struct SheetContext {
    pub sheet: Arc<Sheet>,
    pub layout: Option<Arc<Sheet>>,
    pub master: Option<Arc<Sheet>>,
    pub theme: Arc<Theme>,
    /// The part of the theme, whose relationships lead to the pictures in it.
    pub theme_uri: Arc<str>,
    pub colors: ColorMap,
    pub table_styles: Arc<TableStyleList>,
    /// The file with the pictures and the charts.
    pub package: Arc<Package>,
    pub(super) default_text: Arc<ListStyle>,
    /// The sizes of a page of notes and of a slide.
    pub(super) sizes: [(i64, i64); 2],
}

impl SheetContext {
    pub fn theme_context(&self) -> ThemeContext<'_> {
        ThemeContext { theme: &self.theme, map: &self.colors }
    }

    /// The context of the layout or the master behind the sheet, for the shapes that are shown from
    /// there. Their colors are those of the sheet in front.
    pub fn behind(&self, kind: SheetKind) -> Option<SheetContext> {
        let (sheet, master) = match kind {
            SheetKind::Layout => (self.layout.clone()?, self.master.clone()),
            _ => (self.master.clone()?, None),
        };
        Some(Self { sheet, layout: None, master, ..self.clone() })
    }

    /// Whether another context gives every shape the same look.
    pub fn is_same(&self, other: &Self) -> bool {
        let same = |one: &Option<Arc<Sheet>>, two: &Option<Arc<Sheet>>| match (one, two) {
            (Some(one), Some(two)) => Arc::ptr_eq(one, two),
            (None, None) => true,
            _ => false,
        };
        same(&self.layout, &other.layout)
            && same(&self.master, &other.master)
            && Arc::ptr_eq(&self.theme, &other.theme)
            && self.colors == other.colors
            && Arc::ptr_eq(&self.default_text, &other.default_text)
            && Arc::ptr_eq(&self.table_styles, &other.table_styles)
    }

    /// The placeholders a shape is based on: the one of the layout and the one of the master.
    pub fn bases(&self, shape: &Shape) -> [Option<&Arc<Shape>>; 2] {
        let Some(placeholder) = &shape.placeholder else { return [None, None] };
        let layout = self.layout.as_ref().and_then(|layout| placeholder.in_layout(&layout.shapes));
        let of_layout = layout.and_then(|shape| shape.placeholder.as_ref());
        let master = self.master.as_ref().and_then(|master| of_layout.unwrap_or(placeholder).in_master(&master.shapes));
        [layout, master]
    }

    fn chain<'s>(&'s self, shape: &'s Shape) -> impl Iterator<Item = &'s Shape> {
        std::iter::once(shape).chain(self.bases(shape).into_iter().flatten().map(|base| &**base))
    }

    /// Where a shape is, in the coordinates of the group it is in.
    pub fn transform(&self, shape: &Shape) -> Option<Transform2D> {
        let own = self.chain(shape).find_map(|shape| shape.properties.transform);
        own.or_else(|| {
            // Some programs write a master of notes without places.
            let is_notes = matches!(self.sheet.kind, SheetKind::Notes | SheetKind::NotesMaster);
            let kind = shape.placeholder.as_ref().filter(|_| is_notes)?.kind;
            super::template::notes_place(kind, self.sizes[0], self.sizes[1])
        })
    }

    pub fn geometry(&self, shape: &Shape) -> Option<Geometry> {
        self.chain(shape).find_map(|shape| shape.properties.geometry.clone())
    }

    /// How a shape is painted. `group` is the fill of the group it is in.
    pub fn appearance<'s>(&'s self, shape: &'s Shape, group: Option<&Styled<Fill>>) -> Appearance {
        let level = |shape: &'s Shape| Level { properties: &shape.properties, style: shape.style.as_deref() };
        let levels: Vec<Level<'_>> = self.chain(shape).map(level).collect();
        Appearance::inherited(&levels, group, self.theme_context())
    }

    /// The properties of the text body of a shape.
    pub fn body_properties(&self, shape: &Shape) -> BodyProperties {
        let mut properties = BodyProperties::default();
        for text in self.chain(shape).filter_map(|shape| shape.text.as_ref()) {
            properties.inherit(&text.properties);
        }
        properties
    }

    /// What the text of a shape inherits beside the styles of the shape itself.
    pub fn text_styles(&self, shape: &Shape) -> ListStyle {
        let mut styles = ListStyle::default();
        let is_placeholder = shape.placeholder.is_some();
        // The color that a style gives to a placeholder comes before what its layout says. It keeps
        // the font of titles and bodies.
        let color_of = |shape: &Shape| {
            let fill = shape.style.as_ref().filter(|_| is_placeholder)?.font_color.clone().map(Fill::Solid);
            Some(font_style(CharacterProperties { fill, ..CharacterProperties::default() }))
        };
        styles.inherit(&color_of(shape).unwrap_or_default());
        let bases = self.bases(shape);
        let is_based_on_title =
            bases[0].and_then(|base| base.placeholder.as_ref()).is_some_and(|base| base.kind.is_title());
        for (base, sheet) in bases.into_iter().zip([&self.layout, &self.master]) {
            let (Some(base), Some(sheet)) = (base, sheet) else { continue };
            if let Some(text) = &base.text {
                styles.inherit(&of_sheet(&text.list_style, sheet));
            }
            styles.inherit(&color_of(base).unwrap_or_default());
        }
        let of_master = self.master.as_ref().unwrap_or(&self.sheet).text_styles.as_ref();
        match (&shape.placeholder, of_master) {
            (Some(placeholder), Some(master)) => {
                let TextStyles { title, body, other } = &**master;
                let is_notes = matches!(self.sheet.kind, SheetKind::Notes | SheetKind::NotesMaster);
                let of_kind = match placeholder.kind {
                    kind if kind.is_title() || is_based_on_title => title,
                    kind if kind.is_body() || is_notes => body,
                    _ => other,
                };
                styles.inherit(&of_sheet(of_kind, self.master.as_ref().unwrap_or(&self.sheet)));
            }
            (None, _) => {
                if let Some(style) = &shape.style {
                    styles.inherit(&font_of(style));
                }
            }
            _ => {}
        }
        // The styles of a master say everything about its placeholders: what they leave out is not taken
        // from the text of the presentation.
        if !is_placeholder || of_master.is_none() {
            styles.inherit(&self.default_text);
        }
        if let (None, Some(master)) = (&shape.placeholder, of_master) {
            styles.inherit(&master.other);
        }
        styles
    }

    /// What text inherits that is in no shape, such as the one of a table.
    pub fn plain_styles(&self) -> ListStyle {
        let mut styles = ListStyle::clone(&self.default_text);
        if let Some(master) = self.master.as_ref().unwrap_or(&self.sheet).text_styles.as_ref() {
            styles.inherit(&master.other);
        }
        styles
    }

    /// The fill behind the shapes.
    pub fn background(&self) -> Option<Styled<Fill>> {
        let sheets = [Some(&self.sheet), self.layout.as_ref(), self.master.as_ref()];
        let background = sheets.into_iter().flatten().find_map(|sheet| sheet.background.as_ref())?;
        match background {
            Background::Own { fill, .. } => Some(Styled { value: fill.clone(), placeholder: None }),
            Background::Theme(reference) => {
                let context = self.theme_context();
                let placeholder = reference.color.as_ref().map(|color| context.resolve(color));
                Some(Styled { value: self.theme.formats.fill(reference.index)?.clone(), placeholder })
            }
        }
    }
}

/// Styles of another sheet, for the text of this one: the pictures of bullets have the address of
/// their part, as the relationships of that sheet are not those of this one.
fn of_sheet<'s>(styles: &'s ListStyle, sheet: &Sheet) -> Cow<'s, ListStyle> {
    let has_picture = |level: &&Option<Arc<ParagraphProperties>>| {
        level.as_ref().is_some_and(|level| matches!(level.bullet, Some(Bullet::Picture(_))))
    };
    if !styles.levels.iter().chain([&styles.default]).any(|level| has_picture(&level)) {
        return Cow::Borrowed(styles);
    }
    let mut styles = styles.clone();
    for level in styles.levels.iter_mut().chain([&mut styles.default]).flatten() {
        if let Some(Bullet::Picture(blip)) = &mut Arc::make_mut(level).bullet {
            blip.embed = blip.embed.take().and_then(|id| sheet.resolve(&id)).map(SmallStr::from);
        }
    }
    Cow::Owned(styles)
}

/// The font and the color that the style of a shape gives to its text.
fn font_of(style: &ShapeStyle) -> ListStyle {
    let fonts = match style.font {
        FontIndex::Major => Some(["+mj-lt", "+mj-ea", "+mj-cs"]),
        FontIndex::Minor => Some(["+mn-lt", "+mn-ea", "+mn-cs"]),
        FontIndex::None => None,
    };
    let font = |index: usize| fonts.map(|fonts| TextFont::new(fonts[index]));
    let characters = CharacterProperties {
        fill: style.font_color.clone().map(Fill::Solid),
        latin: font(0),
        east_asian: font(1),
        complex: font(2),
        ..CharacterProperties::default()
    };
    font_style(characters)
}

fn font_style(characters: CharacterProperties) -> ListStyle {
    ListStyle::uniform(ParagraphProperties { characters: Some(Arc::new(characters)), ..ParagraphProperties::default() })
}
