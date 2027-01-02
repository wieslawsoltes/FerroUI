//! The styles PowerPoint offers for every table. A document has the definition of each one that it
//! uses; those here are for new tables and for documents that lack one. They were written from how
//! the styles look.

use super::style::{PartBorders, PartStyle, PartText, TableFont, TablePart, TableStyle, Themed};
use crate::color::{DrawingColor, SchemeColor, SchemeSlot, TransformKind};
use crate::fill::Fill;
use crate::line::{CompoundLine, DashKind, Line, LineCap, LineDash};
use crate::properties::{FontIndex, StyleReference};
use ferroui_openxml::SmallStr;

/// A group of styles that differ only in their accent color.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StyleFamily {
    NoStyleNoGrid,
    NoStyleTableGrid,
    Themed1,
    Themed2,
    Light1,
    Light2,
    Light3,
    Medium1,
    Medium2,
    Medium3,
    Medium4,
    Dark1,
    Dark2,
}

/// A style of the gallery.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BuiltInStyle {
    pub id: &'static str,
    pub family: StyleFamily,
    /// The accent color from 1 to 6; 0 is the color of the text.
    pub accent: u8,
}

const fn style(family: StyleFamily, accent: u8, id: &'static str) -> BuiltInStyle {
    BuiltInStyle { id, family, accent }
}

use StyleFamily as F;

static STYLES: [BuiltInStyle; 74] = [
    style(F::NoStyleNoGrid, 0, "{2D5ABB26-0587-4C30-8999-92F81FD0307C}"),
    style(F::Themed1, 1, "{3C2FFA5D-87B4-456A-9821-1D502468CF0F}"),
    style(F::Themed1, 2, "{284E427A-3D55-4303-BF80-6455036E1DE7}"),
    style(F::Themed1, 3, "{69C7853C-536D-4A76-A0AE-DD22124D55A5}"),
    style(F::Themed1, 4, "{775DCB02-9BB8-47FD-8907-85C794F793BA}"),
    style(F::Themed1, 5, "{35758FB7-9AC5-4552-8A53-C91805E547FA}"),
    style(F::Themed1, 6, "{08FB837D-C827-4EFA-A057-4D05807E0F7C}"),
    style(F::NoStyleTableGrid, 0, BuiltInStyle::TABLE_GRID),
    style(F::Themed2, 1, "{D113A9D2-9D6B-4929-AA2D-F23B5EE8CBE7}"),
    style(F::Themed2, 2, "{18603FDC-E32A-4AB5-989C-0864C3EAD2B8}"),
    style(F::Themed2, 3, "{306799F8-075E-4A3A-A7F6-7FBC6576F1A4}"),
    style(F::Themed2, 4, "{E269D01E-BC32-4049-B463-5C60D7B0CCD2}"),
    style(F::Themed2, 5, "{327F97BB-C833-4FB7-BDE5-3F7075034690}"),
    style(F::Themed2, 6, "{638B1855-1B75-4FBE-930C-398BA8C253C6}"),
    style(F::Light1, 0, "{9D7B26C5-4107-4FEC-AEDC-1716B250A1EF}"),
    style(F::Light1, 1, "{3B4B98B0-60AC-42C2-AFA5-B58CD77FA1E5}"),
    style(F::Light1, 2, "{0E3FDE45-AF77-4B5C-9715-49D594BDF05E}"),
    style(F::Light1, 3, "{C083E6E3-FA7D-4D7B-A595-EF9225AFEA82}"),
    style(F::Light1, 4, "{D27102A9-8310-4765-A935-A1911B00CA55}"),
    style(F::Light1, 5, "{5FD0F851-EC5A-4D38-B0AD-8093EC10F338}"),
    style(F::Light1, 6, "{68D230F3-CF80-4859-8CE7-A43EE81993B5}"),
    style(F::Light2, 0, "{7E9639D4-E3E2-4D34-9284-5A2195B3D0D7}"),
    style(F::Light2, 1, "{69012ECD-51FC-41F1-AA8D-1B2483CD663E}"),
    style(F::Light2, 2, "{72833802-FEF1-4C79-8D5D-14CF1EAF98D9}"),
    style(F::Light2, 3, "{F2DE63D5-997A-4646-A377-4702673A728D}"),
    style(F::Light2, 4, "{17292A2E-F333-43FB-9621-5CBBE7FDCDCB}"),
    style(F::Light2, 5, "{5A111915-BE36-4E01-A7E5-04B1672EAD32}"),
    style(F::Light2, 6, "{912C8C85-51F0-491E-9774-3900AFEF0FD7}"),
    style(F::Light3, 0, "{616DA210-FB5B-4158-B5E0-FEB733F419BA}"),
    style(F::Light3, 1, "{BC89EF96-8CEA-46FF-86C4-4CE0E7609802}"),
    style(F::Light3, 2, "{5DA37D80-6434-44D0-A028-1B22A696006F}"),
    style(F::Light3, 3, "{8799B23B-EC83-4686-B30A-512413B5E67A}"),
    style(F::Light3, 4, "{ED083AE6-46FA-4A59-8FB0-9F97EB10719F}"),
    style(F::Light3, 5, "{BDBED569-4797-4DF1-A0F4-6AAB3CD982D8}"),
    style(F::Light3, 6, "{E8B1032C-EA38-4F05-BA0D-38AFFFC7BED3}"),
    style(F::Medium1, 0, "{793D81CF-94F2-401A-BA57-92F5A7B2D0C5}"),
    style(F::Medium1, 1, "{B301B821-A1FF-4177-AEE7-76D212191A09}"),
    style(F::Medium1, 2, "{9DCAF9ED-07DC-4A11-8D7F-57B35C25682E}"),
    style(F::Medium1, 3, "{1FECB4D8-DB02-4DC6-A0A2-4F2EBAE1DC90}"),
    style(F::Medium1, 4, "{1E171933-4619-4E11-9A3F-F7608DF75F80}"),
    style(F::Medium1, 5, "{FABFCF23-3B69-468F-B69F-88F6DE6A72F2}"),
    style(F::Medium1, 6, "{10A1B5D5-9B99-4C35-A422-299274C87663}"),
    style(F::Medium2, 0, "{073A0DAA-6AF3-43AB-8588-CEC1D06C72B9}"),
    style(F::Medium2, 1, BuiltInStyle::DEFAULT),
    style(F::Medium2, 2, "{21E4AEA4-8DFA-4A89-87EB-49C32662AFE0}"),
    style(F::Medium2, 3, "{F5AB1C69-6EDB-4FF4-983F-18BD219EF322}"),
    style(F::Medium2, 4, "{00A15C55-8517-42AA-B614-E9B94910E393}"),
    style(F::Medium2, 5, "{7DF18680-E054-41AD-8BC1-D1AEF772440D}"),
    style(F::Medium2, 6, "{93296810-A885-4BE3-A3E7-6D5BEEA58F35}"),
    style(F::Medium3, 0, "{8EC20E35-A176-4012-BC5E-935CFFF8708E}"),
    style(F::Medium3, 1, "{6E25E649-3F16-4E02-A733-19D2CDBF48F0}"),
    style(F::Medium3, 2, "{85BE263C-DBD7-4A20-BB59-AAB30ACAA65A}"),
    style(F::Medium3, 3, "{EB344D84-9AFB-497E-A393-DC336BA19D2E}"),
    style(F::Medium3, 4, "{EB9631B5-78F2-41C9-869B-9F39066F8104}"),
    style(F::Medium3, 5, "{74C1A8A3-306A-4EB7-A6B1-4F7E0EB9C5D6}"),
    style(F::Medium3, 6, "{2A488322-F2BA-4B5B-9748-0D474271808F}"),
    style(F::Medium4, 0, "{D7AC3CCA-C797-4891-BE02-D94E43425B78}"),
    style(F::Medium4, 1, "{69CF1AB2-1976-4502-BF36-3FF5EA218861}"),
    style(F::Medium4, 2, "{8A107856-5554-42FB-B03E-39F5DBC370BA}"),
    style(F::Medium4, 3, "{0505E3EF-67EA-436B-97B2-0124C06EBD24}"),
    style(F::Medium4, 4, "{C4B1156A-380E-4F78-BDF5-A606A8083BF9}"),
    style(F::Medium4, 5, "{22838BEF-8BB2-4498-84A7-C5851F593DF1}"),
    style(F::Medium4, 6, "{16D9F66E-5EB9-4882-86FB-DCBF35E3C3E4}"),
    style(F::Dark1, 0, "{E8034E78-7F5D-4C2E-B375-FC64B27BC917}"),
    style(F::Dark1, 1, "{125E5076-3810-47DD-B79F-674D7AD40C01}"),
    style(F::Dark1, 2, "{37CE84F3-28C3-443E-9E96-99CF82512B78}"),
    style(F::Dark1, 3, "{D03447BB-5D67-496B-8E87-E561075AD55C}"),
    style(F::Dark1, 4, "{E929F9F4-4A8F-4326-A1B4-22849713DDAB}"),
    style(F::Dark1, 5, "{8FD4443E-F989-4FC4-A0C8-D5A2AF1F390B}"),
    style(F::Dark1, 6, "{AF606853-7671-496A-8E4F-DF71F8EC918B}"),
    style(F::Dark2, 0, "{5202B0CA-FC54-4496-8BCA-5EF66A818D29}"),
    style(F::Dark2, 1, "{0660B408-B3CF-4A94-85FC-2B1E0A45F4A2}"),
    style(F::Dark2, 3, "{91EBBBCC-DAD2-459C-BE2E-F6DE35CF9A28}"),
    style(F::Dark2, 5, "{46F890A9-2807-4EBB-B81D-B2AA78EC7F39}"),
];

type Borders = PartBorders;
type OptionalLine = Option<Themed<Line>>;

fn scheme(slot: SchemeSlot) -> DrawingColor {
    DrawingColor::scheme(SchemeColor::Slot(slot))
}

fn line(color: DrawingColor, points: f64) -> OptionalLine {
    Some(Themed::Own(Line {
        width: Some((points * 12_700.0) as i64),
        cap: Some(LineCap::Flat),
        compound: Some(CompoundLine::Single),
        fill: Some(Fill::Solid(color)),
        dash: Some(LineDash::Preset(DashKind::Solid)),
        ..Line::default()
    }))
}

fn double(color: DrawingColor) -> OptionalLine {
    let line = line(color, 4.0);
    line.map(|line| match line {
        Themed::Own(line) => Themed::Own(Line { compound: Some(CompoundLine::Double), ..line }),
        line => line,
    })
}

fn no_line() -> OptionalLine {
    Some(Themed::Own(Line::none()))
}

fn theme_line(index: u32, color: DrawingColor) -> OptionalLine {
    Some(Themed::Theme(StyleReference::new(index, color)))
}

fn solid(color: DrawingColor) -> Option<Themed<Fill>> {
    Some(Themed::Own(Fill::Solid(color)))
}

fn theme_fill(index: u32, color: DrawingColor) -> Option<Themed<Fill>> {
    Some(Themed::Theme(StyleReference::new(index, color)))
}

fn text(color: DrawingColor, bold: bool) -> Option<PartText> {
    let font = TableFont::Theme { font: FontIndex::Minor, color: None };
    Some(PartText { bold: bold.then_some(true), font: Some(font), color: Some(color), ..PartText::default() })
}

/// The same line around a part and between its cells.
fn grid(line: &OptionalLine) -> Borders {
    Borders { inside_horizontal: line.clone(), inside_vertical: line.clone(), ..frame(line) }
}

fn frame(line: &OptionalLine) -> Borders {
    Borders { left: line.clone(), right: line.clone(), top: line.clone(), bottom: line.clone(), ..Borders::default() }
}

fn top(line: OptionalLine) -> Borders {
    Borders { top: line, ..Borders::default() }
}

fn bottom(line: OptionalLine) -> Borders {
    Borders { bottom: line, ..Borders::default() }
}

fn part(text: Option<PartText>, borders: Borders, fill: Option<Themed<Fill>>) -> PartStyle {
    let borders = (borders != Borders::default()).then_some(borders);
    PartStyle { text, borders, fill, three_d: None }
}

impl BuiltInStyle {
    /// The style of a new table.
    pub const DEFAULT: &'static str = "{5C22544A-7EE6-4342-B048-85BDC9FD1C3A}";

    /// The identifier of the style with nothing but lines.
    pub const TABLE_GRID: &'static str = "{5940675A-B579-460E-94D1-54222C63F5DA}";

    /// The styles in the order of the gallery.
    pub fn all() -> &'static [BuiltInStyle] {
        &STYLES
    }

    pub fn find(id: &str) -> Option<&'static BuiltInStyle> {
        STYLES.iter().find(|style| style.id.eq_ignore_ascii_case(id))
    }

    pub fn name(&self) -> String {
        let family = match self.family {
            F::NoStyleNoGrid => return "No Style, No Grid".into(),
            F::NoStyleTableGrid => return "No Style, Table Grid".into(),
            F::Themed1 => "Themed Style 1",
            F::Themed2 => "Themed Style 2",
            F::Light1 => "Light Style 1",
            F::Light2 => "Light Style 2",
            F::Light3 => "Light Style 3",
            F::Medium1 => "Medium Style 1",
            F::Medium2 => "Medium Style 2",
            F::Medium3 => "Medium Style 3",
            F::Medium4 => "Medium Style 4",
            F::Dark1 => "Dark Style 1",
            F::Dark2 if self.accent > 0 => {
                return format!("Dark Style 2 - Accent {}/Accent {}", self.accent, self.accent + 1)
            }
            F::Dark2 => "Dark Style 2",
        };
        if self.accent == 0 {
            family.into()
        } else {
            format!("{family} - Accent {}", self.accent)
        }
    }

    /// The accent color of the style, or the one `offset` behind it.
    fn accent(&self, offset: u8) -> DrawingColor {
        const ACCENTS: [SchemeSlot; 6] = [
            SchemeSlot::Accent1,
            SchemeSlot::Accent2,
            SchemeSlot::Accent3,
            SchemeSlot::Accent4,
            SchemeSlot::Accent5,
            SchemeSlot::Accent6,
        ];
        scheme(ACCENTS[usize::from(self.accent + offset - 1).min(5)])
    }

    /// The definition of the style.
    pub fn build(&self) -> TableStyle {
        use TablePart as P;
        // Styles without fills of their own are on the background of the slide, and have its colors.
        let is_on_slide = matches!(
            self.family,
            F::NoStyleNoGrid | F::NoStyleTableGrid | F::Themed1 | F::Light1 | F::Light2 | F::Light3
        );
        let (light, dark) = if is_on_slide {
            (SchemeColor::Background1, SchemeColor::Text1)
        } else {
            (SchemeColor::Slot(SchemeSlot::Light1), SchemeColor::Slot(SchemeSlot::Dark1))
        };
        let (light, dark) = (DrawingColor::scheme(light), DrawingColor::scheme(dark));
        let color = if self.accent == 0 { dark.clone() } else { self.accent(0) };
        let tint = |percent: i32| color.clone().with(TransformKind::Tint, percent * 1_000);
        let shade = |percent: i32| color.clone().with(TransformKind::Shade, percent * 1_000);
        let alpha = |color: &DrawingColor, percent: i32| color.clone().with(TransformKind::Alpha, percent * 1_000);
        let none = Borders::default;
        let mut style = TableStyle { id: SmallStr::new(self.id), name: self.name(), ..TableStyle::default() };
        let mut set = |parts: &[TablePart], look: PartStyle| {
            for part in parts {
                *style.part_mut(*part) = look.clone();
            }
        };
        let (bands, columns) = ([P::OddRows, P::OddColumns], [P::LastColumn, P::FirstColumn]);
        match self.family {
            F::NoStyleNoGrid => {
                set(&[P::Whole], part(text(dark, false), grid(&no_line()), Some(Themed::Own(Fill::None))))
            }
            F::NoStyleTableGrid => {
                set(
                    &[P::Whole],
                    part(text(dark.clone(), false), grid(&line(dark, 1.0)), Some(Themed::Own(Fill::None))),
                );
            }
            F::Themed1 => {
                let thin = theme_line(1, color.clone());
                let thick = theme_line(2, color.clone());
                set(&[P::Whole], part(text(dark, false), grid(&thin), Some(Themed::Own(Fill::None))));
                set(&bands, part(None, none(), solid(alpha(&color, 40))));
                set(&columns, part(text_bold(), frame(&thick), None));
                set(&[P::LastRow], part(text_bold(), frame(&thick), None));
                let heading = Borders { inside_vertical: thin, ..frame(&thick) };
                set(&[P::FirstRow], part(text(light, true), heading, theme_fill(1, color.clone())));
            }
            F::Themed2 => {
                let thin = theme_line(1, light.clone());
                let around = theme_line(1, tint(50));
                set(
                    &[P::Whole],
                    part(
                        text(light.clone(), false),
                        Borders { inside_horizontal: no_line(), inside_vertical: no_line(), ..frame(&around) },
                        None,
                    ),
                );
                set(&bands, part(None, none(), solid(alpha(&light, 20))));
                set(&[P::LastColumn], part(text_bold(), Borders { left: thin.clone(), ..none() }, None));
                set(&[P::FirstColumn], part(text_bold(), Borders { right: thin.clone(), ..none() }, None));
                set(&[P::LastRow], part(text_bold(), top(thin.clone()), None));
                set(&[P::FirstRow], part(text_bold(), bottom(theme_line(2, light)), None));
                style.background = theme_fill(3, color.clone());
                style.effects = Some(Themed::Theme(StyleReference::new(3, color)));
            }
            F::Light1 => {
                let rule = line(color.clone(), 1.0);
                let rules = Borders { top: rule.clone(), bottom: rule.clone(), ..none() };
                set(&[P::Whole], part(text(dark, false), rules, Some(Themed::Own(Fill::None))));
                set(&bands, part(None, none(), solid(alpha(&color, 20))));
                set(&columns, part(text_bold(), none(), None));
                set(&[P::LastRow], part(text_bold(), top(rule.clone()), Some(Themed::Own(Fill::None))));
                set(&[P::FirstRow], part(text_bold(), bottom(rule), Some(Themed::Own(Fill::None))));
            }
            F::Light2 => {
                let around = theme_line(1, color.clone());
                set(&[P::Whole], part(text(dark, false), frame(&around), None));
                let band = Borders { top: around.clone(), bottom: around.clone(), ..none() };
                set(&[P::OddRows], part(None, band, None));
                let band = Borders { left: around.clone(), right: around.clone(), ..none() };
                set(&[P::OddColumns, P::EvenColumns], part(None, band, None));
                set(&columns, part(text_bold(), none(), None));
                set(&[P::LastRow], part(text_bold(), top(double(color.clone())), None));
                set(&[P::FirstRow], part(text(light, true), none(), theme_fill(1, color)));
            }
            F::Light3 => {
                let rule = line(color.clone(), 1.0);
                set(&[P::Whole], part(text(dark, false), grid(&rule), Some(Themed::Own(Fill::None))));
                set(&bands, part(None, none(), solid(alpha(&color, 20))));
                set(&columns, part(text_bold(), none(), None));
                set(&[P::LastRow], part(text_bold(), top(double(color.clone())), Some(Themed::Own(Fill::None))));
                let heading = bottom(line(color.clone(), 2.0));
                set(&[P::FirstRow], part(text(color, true), heading, Some(Themed::Own(Fill::None))));
            }
            F::Medium1 => {
                let rule = line(color.clone(), 1.0);
                let lines = Borders { inside_horizontal: rule.clone(), inside_vertical: no_line(), ..frame(&rule) };
                set(&[P::Whole], part(text(dark, false), lines, solid(light.clone())));
                set(&bands, part(None, none(), solid(tint(20))));
                set(&columns, part(text_bold(), none(), None));
                set(&[P::LastRow], part(text_bold(), top(double(color.clone())), solid(light.clone())));
                set(&[P::FirstRow], part(text(light, true), none(), solid(color)));
            }
            F::Medium2 => {
                let rule = line(light.clone(), 1.0);
                set(&[P::Whole], part(text(dark, false), grid(&rule), solid(tint(20))));
                set(&bands, part(None, none(), solid(tint(40))));
                set(&columns, part(text(light.clone(), true), none(), solid(color.clone())));
                let thick = || line(light.clone(), 3.0);
                set(&[P::LastRow], part(text(light.clone(), true), top(thick()), solid(color.clone())));
                set(&[P::FirstRow], part(text(light.clone(), true), bottom(thick()), solid(color)));
            }
            F::Medium3 => {
                let thick = || line(dark.clone(), 2.0);
                let lines = Borders {
                    left: no_line(),
                    right: no_line(),
                    top: thick(),
                    bottom: thick(),
                    inside_horizontal: no_line(),
                    inside_vertical: no_line(),
                    ..none()
                };
                set(&[P::Whole], part(text(dark.clone(), false), lines, solid(light.clone())));
                set(&bands, part(None, none(), solid(dark.clone().with(TransformKind::Tint, 20_000))));
                set(&columns, part(text(light.clone(), true), none(), solid(color.clone())));
                set(&[P::LastRow], part(text_bold(), top(double(dark.clone())), solid(light.clone())));
                set(&[P::BottomRight, P::BottomLeft], part(text(dark.clone(), true), none(), None));
                set(&[P::FirstRow], part(text(light, true), bottom(thick()), solid(color)));
            }
            F::Medium4 => {
                let rule = line(color.clone(), 1.0);
                set(&[P::Whole], part(text(dark, false), grid(&rule), solid(tint(20))));
                set(&bands, part(None, none(), solid(tint(40))));
                set(&columns, part(text_bold(), none(), None));
                set(&[P::LastRow], part(text_bold(), top(line(color.clone(), 2.0)), solid(tint(20))));
                set(&[P::FirstRow], part(text(color.clone(), true), none(), solid(tint(20))));
            }
            F::Dark1 => {
                // Without an accent the table is gray, and the bands are darker than it.
                let (fill, band, edge) = if self.accent == 0 {
                    (tint(20), tint(40), tint(60))
                } else {
                    (color.clone(), shade(60), shade(60))
                };
                let words = if self.accent == 0 { dark.clone() } else { light.clone() };
                let thick = || line(light.clone(), 2.0);
                set(&[P::Whole], part(text(words, false), grid(&no_line()), solid(fill)));
                set(&bands, part(None, none(), solid(band)));
                set(
                    &[P::LastColumn],
                    part(text(light.clone(), true), Borders { left: thick(), ..none() }, solid(edge.clone())),
                );
                set(
                    &[P::FirstColumn],
                    part(text(light.clone(), true), Borders { right: thick(), ..none() }, solid(edge)),
                );
                let end = if self.accent == 0 { tint(60) } else { shade(40) };
                set(&[P::LastRow], part(text(light.clone(), true), top(thick()), solid(end)));
                set(&[P::FirstRow], part(text(light.clone(), true), bottom(thick()), solid(dark)));
            }
            F::Dark2 => {
                let heading = if self.accent == 0 { dark.clone() } else { self.accent(1) };
                set(&[P::Whole], part(text(dark.clone(), false), grid(&no_line()), solid(tint(20))));
                set(&bands, part(None, none(), solid(tint(40))));
                set(&columns, part(text_bold(), none(), None));
                set(&[P::LastRow], part(text_bold(), top(double(dark)), solid(tint(20))));
                set(&[P::FirstRow], part(text(light, true), none(), solid(heading)));
            }
        }
        style
    }
}

fn text_bold() -> Option<PartText> {
    Some(PartText { bold: Some(true), ..PartText::default() })
}
