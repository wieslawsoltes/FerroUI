//! What stands in the corners of pages of notes and of handouts: the header, the date, the footer
//! and the number of the page. Their masters say where it is and which of it is seen (`p:hf`).

use super::presentation::Master;
use super::sheet::{Background, Sheet, SheetKind};
use super::{Placeholder, PlaceholderKind, PlaceholderSize, Presentation, Shape};
use ferroui_drawingml::color::{DrawingColor, SchemeColor};
use ferroui_drawingml::properties::{Geometry, StyleReference};
use ferroui_drawingml::text::{
    CharacterProperties, ListStyle, ParagraphProperties, TextAlignment, TextAnchor, TextBody,
};
use ferroui_drawingml::transform::{EmuRect, Transform2D};
use ferroui_drawingml::xml::ElementExt;
use ferroui_openxml::{ct, rel, Element, Ns};
use std::sync::Arc;
use PlaceholderKind as K;

/// What can stand in the corners, in the order of a new master.
pub(crate) const CORNERS: [PlaceholderKind; 4] = [K::Header, K::Date, K::Footer, K::SlideNumber];

/// Where something in the corner of a page is.
pub(super) fn corner_place(kind: K, (width, height): (i64, i64)) -> Option<Transform2D> {
    let (is_right, is_bottom) = match kind {
        K::Header => (false, false),
        K::Date => (true, false),
        K::Footer => (false, true),
        K::SlideNumber => (true, true),
        _ => return None,
    };
    let size = (width * 13 / 30, height / 20);
    let (x, y) = (if is_right { width - size.0 } else { 0 }, if is_bottom { height - size.1 } else { 0 });
    Some(Transform2D::new(EmuRect::new(x, y, size.0, size.1)))
}

/// The attribute of `p:hf` that turns something in a corner off.
fn attribute(kind: K) -> &'static str {
    match kind {
        K::Header => "hdr",
        K::Date => "dt",
        K::Footer => "ftr",
        _ => "sldNum",
    }
}

impl Sheet {
    /// Whether the pages of this master show a header, a date, a footer or a number; `None` when it
    /// does not say.
    pub fn shows_in_corner(&self, kind: PlaceholderKind) -> Option<bool> {
        let shown = self.child("hf")?;
        Some(shown.flag(attribute(kind)).unwrap_or(true))
    }

    pub(crate) fn show_in_corners(&mut self, shown: impl Fn(PlaceholderKind) -> bool) {
        let mut element = self.child("hf").cloned().unwrap_or_else(|| Element::new(Ns::P, "hf"));
        for kind in CORNERS {
            element.put_flag(attribute(kind), (!shown(kind)).then_some(false));
        }
        self.set_child("hf", Some(element));
    }

    /// Gives a master something in a corner where it is usually.
    pub(crate) fn add_corner(&mut self, kind: PlaceholderKind, index: u32, size: (i64, i64)) -> u32 {
        let (text, name) = match kind {
            K::Date => {
                (TextBody::of_field("{6E1A0B4C-5E5A-4B52-9E63-2F0B5C9F1A01}", "datetimeFigureOut", "‹date›"), "Date")
            }
            K::SlideNumber => {
                (TextBody::of_field("{6E1A0B4C-5E5A-4B52-9E63-2F0B5C9F1A02}", "slidenum", "‹#›"), "Slide Number")
            }
            K::Footer => (TextBody::new(""), "Footer"),
            _ => (TextBody::new(""), "Header"),
        };
        let mut place = Placeholder::new(kind, index);
        place.size = PlaceholderSize::Quarter;
        let mut shape = Shape::placeholder(place, text);
        shape.set_transform(corner_place(kind, size));
        shape.properties_mut().geometry = Some(Geometry::rectangle());
        let text = shape.text_mut();
        let is_bottom = matches!(kind, K::Footer | K::SlideNumber);
        Arc::make_mut(&mut text.properties).anchor = is_bottom.then_some(TextAnchor::Bottom);
        let is_right = matches!(kind, K::Date | K::SlideNumber);
        let style = ParagraphProperties {
            alignment: Some(if is_right { TextAlignment::Right } else { TextAlignment::Left }),
            characters: Some(Arc::new(CharacterProperties { size: Some(1_200), ..CharacterProperties::default() })),
            ..ParagraphProperties::default()
        };
        let mut styles = ListStyle::default();
        styles.levels[0] = Some(Arc::new(style));
        text.list_style = Arc::new(styles);
        self.add_shape(shape, &format!("{name} Placeholder"))
    }

    /// Puts on a page of notes what its master shows in the corners, in the place of what was there.
    pub(crate) fn take_corners(&mut self, master: &Sheet) {
        self.shapes.retain(|shape| shape.placeholder.as_ref().is_none_or(|place| !place.kind.is_footer()));
        for shape in &master.shapes {
            let Some(place) = shape.placeholder.as_ref().filter(|place| place.kind.is_footer()) else { continue };
            // A master that does not say has the number, as in new files.
            if !master.shows_in_corner(place.kind).unwrap_or(place.kind == K::SlideNumber) {
                continue;
            }
            let mut text = TextBody::new("");
            if let Some(own) = &shape.text {
                text.paragraphs.clone_from(&own.paragraphs);
            }
            let stem = shape.name.trim_end_matches(|last: char| last.is_ascii_digit() || last == ' ');
            self.add_shape(Shape::placeholder(place.clone(), text), stem);
        }
    }
}

/// The master of handouts of a new file.
fn handout_master(uri: &str, size: (i64, i64)) -> Sheet {
    let mut sheet = Sheet::new(SheetKind::HandoutMaster, uri);
    let back = DrawingColor::scheme(SchemeColor::Background1);
    sheet.background = Some(Background::Theme(StyleReference::new(1_001, back)));
    for (index, kind) in CORNERS.into_iter().enumerate() {
        sheet.add_corner(kind, index as u32, size);
    }
    sheet
}

impl Presentation {
    /// Adds a part with a copy of the first theme, for a master of its own.
    pub(super) fn add_theme(&mut self) -> (String, Arc<ferroui_drawingml::theme::Theme>) {
        let uri = self.package.free_uri("/ppt/theme/theme", "xml");
        let theme = self.theme(0);
        let data = theme.element().to_part();
        Arc::make_mut(&mut self.package).add_part(&uri, ct::THEME, data);
        (uri, theme)
    }

    /// The master of handouts, when the document has one.
    pub fn handout_master(&self) -> Option<Arc<Sheet>> {
        self.sheet(super::SheetRef::HandoutMaster)
    }

    /// Adds a master for handouts when the document has none.
    pub fn ensure_handout_master(&mut self) {
        if self.handout_master.is_some() {
            return;
        }
        let uri = self.free_uri(SheetKind::HandoutMaster);
        let (theme_uri, theme) = self.add_theme();
        let mut sheet = handout_master(&uri, self.notes_size());
        sheet.relate(rel::THEME, &theme_uri);
        self.handout_master = Some(Arc::new(Master::new(0, sheet, &theme_uri, theme)));
    }
}
