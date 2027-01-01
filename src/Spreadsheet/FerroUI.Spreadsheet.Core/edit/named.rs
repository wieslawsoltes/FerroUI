//! The named styles of a workbook, and its theme.

use super::{EditError, Result};
use crate::style::{
    Border, BorderStyle, CellStyle, Color, Exact, Fill, Font, FontScheme, NamedStyle, StyleChange, StyleParts, Underline,
};
use crate::workbook::Workbook;
use std::sync::Arc;

/// A group of the styles that Excel offers for cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StyleGroup {
    GoodAndBad,
    Data,
    Titles,
    Themed,
    Numbers,
}

impl StyleGroup {
    pub const ALL: [Self; 5] = [Self::GoodAndBad, Self::Data, Self::Titles, Self::Themed, Self::Numbers];

    pub fn name(self) -> &'static str {
        match self {
            Self::GoodAndBad => "Good, Bad and Neutral",
            Self::Data => "Data and Model",
            Self::Titles => "Titles and Headings",
            Self::Themed => "Themed Cell Styles",
            Self::Numbers => "Number Format",
        }
    }
}

const TINT_20: f64 = 0.799_981_688_894_314_4;
const TINT_40: f64 = 0.599_993_896_298_104_9;
const TINT_60: f64 = 0.399_975_585_192_419_2;
const HALF: f64 = 0.499_984_740_745_262;

/// The styles of Excel for the cells of a workbook whose normal font is `normal`, with their groups.
pub fn built_in_styles(normal: &CellStyle) -> Vec<(StyleGroup, NamedStyle)> {
    use StyleGroup as G;
    let none = StyleChange::default;
    let text = |rgb: u32| StyleChange { font_color: Some(Color::rgb(rgb)), ..none() };
    let on = |fill: u32, ink: u32| StyleChange { fill: Some(Fill::solid(Color::rgb(fill))), ..text(ink) };
    let boxed = |change: StyleChange, style: BorderStyle, rgb: u32| {
        let line = Some(Border::new(style, Color::rgb(rgb)));
        StyleChange { left: line, right: line, top: line, bottom: line, ..change }
    };
    let bold = |change: StyleChange| StyleChange { bold: Some(true), ..change };
    let heading = |size: f64, line: Option<(BorderStyle, f64)>| StyleChange {
        font_size: Some(Exact(size)),
        font_color: Some(Color::theme(3, 0.0)),
        bold: Some(true),
        bottom: line.map(|(style, tint)| Border::new(style, Color::theme(4, tint))),
        ..none()
    };
    let link =
        |index: u8| StyleChange { font_color: Some(Color::theme(index, 0.0)), underline: Some(Underline::Single), ..none() };
    let number = |code: &str| StyleChange { number_format: Some(code.into()), ..none() };
    let below =
        |change: StyleChange, style: BorderStyle, color: Color| StyleChange { bottom: Some(Border::new(style, color)), ..change };
    let total = StyleChange {
        font_color: Some(Color::theme(1, 0.0)),
        top: Some(Border::new(BorderStyle::Thin, Color::theme(4, 0.0))),
        bottom: Some(Border::new(BorderStyle::Double, Color::theme(4, 0.0))),
        ..bold(none())
    };
    let title = StyleChange {
        font_size: Some(Exact(18.0)),
        font_color: Some(Color::theme(3, 0.0)),
        font_scheme: Some(FontScheme::Major),
        ..none()
    };
    let mut all: Vec<(G, String, u32, StyleChange)> = [
        (G::GoodAndBad, "Normal", 0, none()),
        (G::GoodAndBad, "Bad", 27, on(0xFF_C7_CE, 0x9C_00_06)),
        (G::GoodAndBad, "Good", 26, on(0xC6_EF_CE, 0x00_61_00)),
        (G::GoodAndBad, "Neutral", 28, on(0xFF_EB_9C, 0x9C_57_00)),
        (G::Data, "Calculation", 22, bold(boxed(on(0xF2_F2_F2, 0xFA_7D_00), BorderStyle::Thin, 0x7F_7F_7F))),
        (
            G::Data,
            "Check Cell",
            23,
            StyleChange {
                font_color: Some(Color::theme(0, 0.0)),
                ..bold(boxed(on(0xA5_A5_A5, 0), BorderStyle::Double, 0x3F_3F_3F))
            },
        ),
        (G::Data, "Explanatory Text", 53, StyleChange { italic: Some(true), ..text(0x7F_7F_7F) }),
        (G::Data, "Followed Hyperlink", 9, link(11)),
        (G::Data, "Hyperlink", 8, link(10)),
        (G::Data, "Input", 20, boxed(on(0xFF_CC_99, 0x3F_3F_76), BorderStyle::Thin, 0x7F_7F_7F)),
        (G::Data, "Linked Cell", 24, below(text(0xFA_7D_00), BorderStyle::Double, Color::rgb(0xFF_80_01))),
        (
            G::Data,
            "Note",
            10,
            boxed(StyleChange { fill: Some(Fill::solid(Color::rgb(0xFF_FF_CC))), ..none() }, BorderStyle::Thin, 0xB2_B2_B2),
        ),
        (G::Data, "Output", 21, bold(boxed(on(0xF2_F2_F2, 0x3F_3F_3F), BorderStyle::Thin, 0x3F_3F_3F))),
        (G::Data, "Warning Text", 11, text(0xFF_00_00)),
        (G::Titles, "Heading 1", 16, heading(15.0, Some((BorderStyle::Thick, 0.0)))),
        (G::Titles, "Heading 2", 17, heading(13.0, Some((BorderStyle::Thick, HALF)))),
        (G::Titles, "Heading 3", 18, heading(11.0, Some((BorderStyle::Medium, TINT_60)))),
        (G::Titles, "Heading 4", 19, heading(11.0, None)),
        (G::Titles, "Title", 15, title),
        (G::Titles, "Total", 25, total),
    ]
    .into_iter()
    .map(|(group, name, number, change)| (group, name.to_owned(), number, change))
    .collect();
    let looks = [("20% - ", 1, TINT_20, 1), ("40% - ", 2, TINT_40, 1), ("60% - ", 3, TINT_60, 0), ("", 0, 0.0, 0)];
    for (prefix, place, tint, ink) in looks {
        for accent in 0..6 {
            let change = StyleChange {
                fill: Some(Fill::solid(Color::theme(4 + accent, tint))),
                font_color: Some(Color::theme(ink, 0.0)),
                ..none()
            };
            all.push((G::Themed, format!("{prefix}Accent{}", accent + 1), 29 + u32::from(accent) * 4 + place, change));
        }
    }
    all.extend([
        (G::Numbers, "Comma".to_owned(), 3, number(r#"_(* #,##0.00_);_(* \(#,##0.00\);_(* "-"??_);_(@_)"#)),
        (G::Numbers, "Comma [0]".to_owned(), 6, number(r#"_(* #,##0_);_(* \(#,##0\);_(* "-"_);_(@_)"#)),
        (G::Numbers, "Currency".to_owned(), 4, number(r#"_("$"* #,##0.00_);_("$"* \(#,##0.00\);_("$"* "-"??_);_(@_)"#)),
        (G::Numbers, "Currency [0]".to_owned(), 7, number(r#"_("$"* #,##0_);_("$"* \(#,##0\);_("$"* "-"_);_(@_)"#)),
        (G::Numbers, "Percent".to_owned(), 5, number("0%")),
    ]);
    let make = |(group, name, number, change): (G, String, u32, StyleChange)| {
        let has_border = [change.left, change.right, change.top, change.bottom].iter().any(Option::is_some);
        let parts = match number {
            0 => StyleParts::default(),
            _ => StyleParts {
                number_format: group == G::Numbers,
                font: group != G::Numbers && name != "Note",
                fill: change.fill.is_some(),
                borders: has_border,
                alignment: false,
                protection: false,
            },
        };
        let mut style = normal.clone();
        change.apply(&mut style);
        (group, NamedStyle { name: name.into(), style, parts, built_in: Some(number), is_hidden: false })
    };
    all.into_iter().map(make).collect()
}

fn is_same(one: &str, two: &str) -> bool {
    one.to_lowercase() == two.to_lowercase()
}

impl Workbook {
    /// A style of the workbook, or the one of Excel that it has not used yet.
    pub fn named_style(&self, name: &str) -> Option<NamedStyle> {
        let named = &self.styles.named;
        let own = named.iter().find(|style| &*style.name == name).cloned();
        own.or_else(|| {
            let all = built_in_styles(&named.first()?.style);
            let (_, mut style) = all.into_iter().find(|(_, style)| &*style.name == name)?;
            let major = &self.theme_fonts.0;
            if style.style.font.scheme == FontScheme::Major {
                style.style.font.name = major.clone();
            }
            Some(style)
        })
    }

    /// The place of a named style, which is added where the workbook has not used it yet.
    pub(crate) fn place_of_style(&mut self, name: &str) -> Result<u32> {
        if let Some(place) = self.styles.named.iter().position(|style| &*style.name == name) {
            return Ok(place as u32);
        }
        let mut style = self.named_style(name).ok_or(EditError::NoData)?;
        let named = &mut Arc::make_mut(&mut self.styles).named;
        style.style.named = named.len() as u32;
        named.push(style);
        Ok(named.len() as u32 - 1)
    }

    /// Adds a named style, or changes the one that is called `old`. Cells that have it change in the
    /// parts that they did not get from elsewhere.
    pub fn set_named_style(&mut self, old: Option<&str>, name: &str, style: CellStyle, parts: StyleParts) -> Result {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 255 {
            return Err(EditError::Invalid("Type a name for the style."));
        }
        let place = old.map(|old| self.place_of_style(old)).transpose()?;
        let taken = |(at, known): (usize, &NamedStyle)| Some(at as u32) != place && is_same(&known.name, name);
        let normal = self.styles.named.first().map(|normal| normal.style.clone()).unwrap_or_default();
        let is_built_in = built_in_styles(&normal).iter().any(|(_, style)| is_same(&style.name, name));
        if self.styles.named.iter().enumerate().any(taken) || (is_built_in && old.is_none_or(|old| !is_same(old, name))) {
            return Err(EditError::Invalid("There is a style with this name already."));
        }
        let table = Arc::make_mut(&mut self.styles);
        match place {
            None => {
                let named = table.named.len() as u32;
                let style = CellStyle { named, ..style };
                table.named.push(NamedStyle { name: name.into(), style, parts, built_in: None, is_hidden: false });
            }
            Some(place) => {
                let before = table.named[place as usize].clone();
                let style = CellStyle { named: place, ..style };
                let known = &mut table.named[place as usize];
                if !is_same(&before.name, name) {
                    known.built_in = None;
                }
                (known.name, known.style, known.parts) = (name.into(), style.clone(), parts);
                table.change_all(|cell| {
                    if cell.named == place {
                        follow(cell, &before.style, &style, parts);
                    }
                });
            }
        }
        Ok(())
    }

    /// Takes a style away. Its cells get the style Normal.
    pub fn remove_named_style(&mut self, name: &str) -> Result {
        let Some(place) = self.styles.named.iter().position(|style| &*style.name == name) else {
            return Err(EditError::NoData);
        };
        if place == 0 {
            return Err(EditError::Invalid("The style Normal can't be deleted."));
        }
        let table = Arc::make_mut(&mut self.styles);
        table.named.remove(place);
        let (place, normal) = (place as u32, table.named[0].style.clone());
        table.change_all(|cell| match cell.named {
            named if named == place => *cell = normal.clone(),
            named if named > place => cell.named = named - 1,
            _ => {}
        });
        for (at, named) in table.named.iter_mut().enumerate() {
            named.style.named = at as u32;
        }
        Ok(())
    }

    /// Gives the theme other colors, in the order of [`Palette::theme`](crate::Palette).
    pub fn set_theme_colors(&mut self, colors: [u32; 12]) {
        if self.palette.theme != colors {
            Arc::make_mut(&mut self.palette).theme = colors;
        }
    }

    /// Gives the theme another font for headings and another one for the text. What has one of the
    /// fonts of the theme gets the new one.
    pub fn set_theme_fonts(&mut self, heading: &str, body: &str) {
        if (&*self.theme_fonts.0, &*self.theme_fonts.1) == (heading, body) {
            return;
        }
        let fonts: (Arc<str>, Arc<str>) = (heading.into(), body.into());
        self.theme_fonts = fonts.clone();
        let rename = |font: &mut Font| match font.scheme {
            FontScheme::Major => font.name = fonts.0.clone(),
            FontScheme::Minor => font.name = fonts.1.clone(),
            FontScheme::None => {}
        };
        let table = Arc::make_mut(&mut self.styles);
        table.named.iter_mut().for_each(|named| rename(&mut named.style.font));
        table.change_all(|style| rename(&mut style.font));
    }
}

/// Lets a cell follow a change of its named style: what it had from the style before.
fn follow(cell: &mut CellStyle, before: &CellStyle, now: &CellStyle, parts: StyleParts) {
    macro_rules! take {
        ($($part:ident => $field:ident),*) => {
            $(if parts.$part && cell.$field == before.$field { cell.$field.clone_from(&now.$field); })*
        };
    }
    take!(number_format => number_format, font => font, fill => fill, borders => borders, alignment => alignment, protection => protection);
}

#[cfg(test)]
mod tests {
    use super::super::tests::*;
    use super::*;

    #[test]
    fn all_styles_of_excel_are_there() {
        let all = built_in_styles(&CellStyle::default());
        assert_eq!(all.len(), 49);
        let mut numbers: Vec<u32> = all.iter().filter_map(|(_, style)| style.built_in).collect();
        numbers.sort_unstable();
        numbers.dedup();
        // 1 and 2 are the levels of an outline, and 12 to 14 were never used.
        assert_eq!(numbers, (0..=53).filter(|number| !matches!(number, 1 | 2 | 12..=14)).collect::<Vec<_>>());
        let accent = all.iter().find(|(_, style)| &*style.name == "40% - Accent3").map(|(_, style)| style.built_in);
        assert_eq!(accent, Some(Some(39)));
    }

    #[test]
    fn a_style_is_added_when_it_is_used() {
        let mut document = document(&[("A1", "1.5")]);
        let sheet = document.workbook().active_sheet;
        let apply = |name: &'static str| move |workbook: &mut Workbook| workbook.apply_named_style(sheet, &[range("A1")], name);
        document.edit("", apply("Good")).unwrap();
        document.edit("", apply("Percent")).unwrap();
        let workbook = document.workbook();
        let style = workbook.styles.get(workbook.active().unwrap().style(cell("A1")));
        assert_eq!((style.font.color, &*style.number_format), (Color::rgb(0x00_61_00), "0%"));
        assert_eq!(workbook.styles.named.iter().map(|style| &*style.name).collect::<Vec<_>>(), ["Normal", "Good", "Percent"]);
        assert!(document.edit("", apply("Nothing")).is_err());
    }

    #[test]
    fn cells_follow_their_style_and_the_theme() {
        let mut document = document(&[("A1", "1"), ("B1", "2")]);
        let sheet = document.workbook().active_sheet;
        let bold = CellStyle { font: Font { bold: true, ..Font::default() }, ..CellStyle::default() };
        document.edit("", |workbook| workbook.set_named_style(None, "Mine", bold.clone(), StyleParts::default())).unwrap();
        document.edit("", |workbook| workbook.apply_named_style(sheet, &[range("A1:B1")], "Mine")).unwrap();
        let red = StyleChange { fill: Some(Fill::solid(Color::rgb(0xFF0000))), ..StyleChange::default() };
        document.edit("", |workbook| workbook.format(sheet, &[range("B1")], &red)).unwrap();
        let mut italic = bold;
        italic.font.italic = true;
        italic.fill = Fill::solid(Color::rgb(0x00FF00));
        document.edit("", |workbook| workbook.set_named_style(Some("Mine"), "Ours", italic, StyleParts::default())).unwrap();
        document
            .edit("", |workbook| {
                workbook.set_theme_fonts("Big", "Small");
                Ok(())
            })
            .unwrap();
        let look = |document: &super::super::Document, at: &str| {
            let workbook = document.workbook();
            CellStyle::clone(workbook.styles.get(workbook.active().unwrap().style(cell(at))))
        };
        let (first, second) = (look(&document, "A1"), look(&document, "B1"));
        assert_eq!((first.fill, &*first.font.name), (Fill::solid(Color::rgb(0x00FF00)), "Small"));
        assert_eq!((second.fill, second.font.italic), (Fill::solid(Color::rgb(0xFF0000)), true));
        for (name, old) in [("good", None), ("OURS", None), (" ", None), ("Normal", Some("Ours"))] {
            let style = CellStyle::default();
            assert!(document.edit("", |workbook| workbook.set_named_style(old, name, style, StyleParts::default())).is_err());
        }
        document.edit("", |workbook| workbook.remove_named_style("Ours")).unwrap();
        assert_eq!((look(&document, "A1").named, look(&document, "A1").font.bold), (0, false));
        assert!(document.edit("", |workbook| workbook.remove_named_style("Normal")).is_err());
        document.undo();
        assert!(look(&document, "A1").font.bold);
    }
}
