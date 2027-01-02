//! Layouts. Old files only say which of some arrangements a slide has; the places come from the
//! master. Presentations of today have a sheet for each of them.

use super::shapes::{footer_index, LayoutPlace};
use super::source::SheetWriter;
use super::styles::{base_of, list_style, text_kind, TextLooks};
use crate::model::{prompt, Placeholder, PlaceholderKind, PlaceholderSize, Shape, Sheet, SheetKind};
use ferroui_drawingml::properties::Geometry;
use ferroui_drawingml::text::VerticalText;
use ferroui_drawingml::transform::{EmuRect, Transform2D};
use std::sync::Arc;
use PlaceholderKind as K;

/// What a slide says about its arrangement.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Arrangement {
    pub number: u32,
    /// The kinds of its placeholders.
    pub kinds: [u8; 8],
}

mod arrangement {
    pub const TITLE: u32 = 0;
    pub const TITLE_AND_BODY: u32 = 1;
    pub const TITLE_ONLY: u32 = 7;
    pub const TWO_COLUMNS: u32 = 8;
    pub const TWO_ROWS: u32 = 9;
    pub const COLUMN_AND_ROWS: u32 = 10;
    pub const ROWS_AND_COLUMN: u32 = 11;
    pub const COLUMNS_AND_ROW: u32 = 13;
    pub const FOUR: u32 = 14;
    pub const ONE: u32 = 15;
    pub const BLANK: u32 = 16;
    pub const VERTICAL: u32 = 17;
    pub const VERTICAL_ROWS: u32 = 18;
}

const VERTICAL_BODY: u8 = 18;
const VERTICAL_OBJECT: u8 = 25;

impl Arrangement {
    /// The type of the layout for it, among those that every master has.
    fn usual(&self) -> Option<&'static str> {
        let is_vertical = |kind: &u8| matches!(*kind, VERTICAL_BODY | VERTICAL_OBJECT);
        Some(match self.number {
            arrangement::TITLE | 2 => "title",
            arrangement::TITLE_AND_BODY if self.kinds.iter().any(is_vertical) => "vertTx",
            arrangement::TITLE_AND_BODY => "obj",
            arrangement::TITLE_ONLY => "titleOnly",
            arrangement::TWO_COLUMNS if !self.kinds.iter().any(is_vertical) => "twoObj",
            // Later versions have more layouts than the format can name.
            arrangement::BLANK => match self.kinds[1..5] {
                [14, 0, ..] => "secHead",
                [14, 19, ..] => "twoTxTwoObj",
                [19, 14, ..] => "objTx",
                [26, 14, ..] => "picTx",
                _ => "blank",
            },
            arrangement::VERTICAL => "vertTitleAndTx",
            _ => return None,
        })
    }

    /// The type of the layout, where there is one for it.
    fn kind(&self) -> Option<&'static str> {
        let is_text = |index: usize| self.kinds[index] == 14;
        Some(match self.number {
            arrangement::TWO_ROWS if is_text(1) => "txOverObj",
            arrangement::TWO_ROWS if is_text(2) => "objOverTx",
            arrangement::COLUMN_AND_ROWS if is_text(1) => "txAndTwoObj",
            arrangement::COLUMN_AND_ROWS => "objAndTwoObj",
            arrangement::ROWS_AND_COLUMN if is_text(3) => "twoObjAndTx",
            arrangement::ROWS_AND_COLUMN => "twoObjAndObj",
            arrangement::COLUMNS_AND_ROW => "twoObjOverTx",
            arrangement::FOUR => "fourObj",
            arrangement::ONE => "objOnly",
            arrangement::VERTICAL_ROWS => "vertTitleAndTxOverChart",
            _ => return None,
        })
    }

    fn name(&self) -> String {
        let names: Vec<&str> = self.kinds.iter().filter_map(|kind| placeholder_name(*kind)).collect();
        match (&names[..], self.number) {
            ([title, one, two], arrangement::TWO_ROWS) => format!("{title} and {one} over {two}"),
            ([all @ .., before, last], _) if !all.is_empty() => format!("{}, {before}, and {last}", all.join(", ")),
            ([one, two], _) => format!("{one} and {two}"),
            ([one], _) => (*one).to_owned(),
            _ => "Custom Layout".to_owned(),
        }
    }
}

fn placeholder_name(kind: u8) -> Option<&'static str> {
    Some(match kind {
        1 | 3 | 13 | 15 => "Title",
        2 | 14 => "Text",
        4 | 16 => "Subtitle",
        17 => "Vertical Title",
        18 => "Vertical Text",
        19 => "Content",
        20 => "Chart",
        21 => "Table",
        22 => "Clip Art",
        23 => "Diagram",
        24 => "Media Clip",
        25 => "Vertical Content",
        26 => "Picture",
        _ => return None,
    })
}

/// A layout of a master, with the arrangement it was made for.
pub(super) struct OldLayout {
    /// The type of a usual layout, or the arrangement.
    pub kind: Result<&'static str, Arrangement>,
    pub sheet: Sheet,
    pub places: Vec<LayoutPlace>,
    /// Whether the file has a sheet of its own for it.
    pub is_own: bool,
}

/// The index of a placeholder with a position in the arrangement.
pub(super) fn place_index(kind: K, position: i32) -> u32 {
    match position {
        _ if kind.is_title() => 0,
        // Without a title, the first place is one for text.
        ..=0 => 9,
        position => position.min(7) as u32,
    }
}

fn place(kind: K, index: u32, bounds: Option<EmuRect>, of: usize) -> LayoutPlace {
    let mut placeholder = Placeholder::new(kind, index);
    placeholder.size = match of {
        text_kind::HALF_BODY => PlaceholderSize::Half,
        text_kind::QUARTER_BODY => PlaceholderSize::Quarter,
        _ => PlaceholderSize::Full,
    };
    LayoutPlace { placeholder, bounds, of }
}

fn vertical(mut place: LayoutPlace) -> LayoutPlace {
    place.placeholder.is_vertical = true;
    place
}

/// Where the master has its title and its text.
#[derive(Clone, Copy, Debug)]
pub(super) struct MasterPlaces {
    pub title: EmuRect,
    pub body: EmuRect,
    pub size: (i64, i64),
}

/// The part of a length that is between two places.
const GAP: i64 = 40;

impl MasterPlaces {
    /// A cell of the room for text that has some columns and rows.
    fn cell(&self, (columns, rows): (i64, i64), (column, row): (i64, i64)) -> EmuRect {
        cell(self.body, (columns, rows), (column, row))
    }

    /// The places of a layout that every master has.
    fn usual(&self, kind: &str) -> Vec<LayoutPlace> {
        let title = || place(K::Title, 0, None, text_kind::TITLE);
        let half = |index, column| place(K::Object, index, Some(self.cell((2, 1), (column, 0))), text_kind::HALF_BODY);
        match kind {
            "title" => {
                let (width, height) = self.size;
                let center = EmuRect::new(width * 3 / 40, height * 31 / 100, width * 17 / 20, height * 21 / 100);
                let below = EmuRect::new(width * 3 / 20, height * 17 / 30, width * 7 / 10, height * 23 / 90);
                vec![
                    place(K::CenteredTitle, 0, Some(center), text_kind::CENTER_TITLE),
                    place(K::Subtitle, 1, Some(below), text_kind::CENTER_BODY),
                ]
            }
            "obj" => vec![title(), place(K::Object, 1, None, text_kind::BODY)],
            "twoObj" => vec![title(), half(1, 0), half(2, 1)],
            "titleOnly" => vec![title()],
            "vertTx" => vec![title(), vertical(place(K::Body, 1, None, text_kind::BODY))],
            "vertTitleAndTx" => self.sides(1),
            _ => Vec::new(),
        }
    }

    /// A vertical title at the right, and the text beside it in some rows.
    fn sides(&self, rows: i64) -> Vec<LayoutPlace> {
        let top = self.title.y.min(self.body.y);
        let all = EmuRect::new(self.body.x, top, self.body.width, self.body.y + self.body.height - top);
        let title = cell(all, (4, 1), (3, 0));
        let beside = EmuRect::new(all.x, all.y, title.x - all.x - all.width / GAP, all.height);
        let mut places = vec![vertical(place(K::Title, 0, Some(title), text_kind::TITLE))];
        for row in 0..rows {
            let bounds = cell(beside, (1, rows), (0, row));
            places.push(vertical(place(K::Body, row as u32 + 1, Some(bounds), text_kind::BODY)));
        }
        places
    }

    /// The places of any other arrangement.
    fn arranged(&self, own: &Arrangement) -> Vec<LayoutPlace> {
        // How many columns and rows there are, and which one it is.
        type Cell = ((i64, i64), (i64, i64));
        let cells: &[Cell] = match own.number {
            arrangement::TWO_COLUMNS => &[((2, 1), (0, 0)), ((2, 1), (1, 0))],
            arrangement::TWO_ROWS => &[((1, 2), (0, 0)), ((1, 2), (0, 1))],
            arrangement::COLUMN_AND_ROWS => &[((2, 1), (0, 0)), ((2, 2), (1, 0)), ((2, 2), (1, 1))],
            arrangement::ROWS_AND_COLUMN => &[((2, 2), (0, 0)), ((2, 2), (0, 1)), ((2, 1), (1, 0))],
            arrangement::COLUMNS_AND_ROW => &[((2, 2), (0, 0)), ((2, 2), (1, 0)), ((1, 2), (0, 1))],
            arrangement::FOUR => &[((2, 2), (0, 0)), ((2, 2), (1, 0)), ((2, 2), (0, 1)), ((2, 2), (1, 1))],
            _ => &[],
        };
        let of = |room: (i64, i64)| match room {
            (2, 2) => text_kind::QUARTER_BODY,
            (1, 1) => text_kind::BODY,
            _ => text_kind::HALF_BODY,
        };
        let sides = if own.number == arrangement::VERTICAL_ROWS { self.sides(2) } else { Vec::new() };
        let mut places: Vec<LayoutPlace> = Vec::new();
        for (position, number) in own.kinds.iter().enumerate() {
            let Some((kind, is_vertical)) = super::shapes::placeholder_kind(*number) else { continue };
            if kind.is_footer() || places.iter().any(|place| place.placeholder.kind.is_title() && kind.is_title()) {
                continue;
            }
            let index = place_index(kind, position as i32);
            let mut new = if let Some(known) = sides.get(position) {
                let mut known = known.clone();
                (known.placeholder.kind, known.placeholder.index) = (kind, index);
                known
            } else if kind.is_title() {
                place(kind, index, None, text_kind::TITLE)
            } else if own.number == arrangement::ONE {
                let (title, body) = (self.title, self.body);
                let top = title.y.min(body.y);
                let all = EmuRect::new(body.x, top, body.width, body.y + body.height - top);
                place(kind, index, Some(all), text_kind::BODY)
            } else {
                match cells.get(position.saturating_sub(1)) {
                    Some((room, at)) => place(kind, index, Some(self.cell(*room, *at)), of(*room)),
                    None => place(kind, index, None, text_kind::BODY),
                }
            };
            new.placeholder.is_vertical = is_vertical;
            places.push(new);
        }
        places
    }
}

fn cell(all: EmuRect, (columns, rows): (i64, i64), (column, row): (i64, i64)) -> EmuRect {
    let gap = all.width / GAP;
    let (width, height) = ((all.width - gap * (columns - 1)) / columns, (all.height - gap * (rows - 1)) / rows);
    EmuRect::new(all.x + column * (width + gap), all.y + row * (height + gap), width, height)
}

/// The layouts that every master gets, with their names.
pub(super) const USUAL: [(&str, &str); 11] = [
    ("title", "Title Slide"),
    ("obj", "Title and Content"),
    ("secHead", "Section Header"),
    ("twoObj", "Two Content"),
    ("twoTxTwoObj", "Comparison"),
    ("titleOnly", "Title Only"),
    ("blank", "Blank"),
    ("objTx", "Content with Caption"),
    ("picTx", "Picture with Caption"),
    ("vertTx", "Title and Vertical Text"),
    ("vertTitleAndTx", "Vertical Title and Text"),
];

/// The shape of a footer on a sheet that is based on a master: it only has the text.
pub(super) fn footer_of(master: &Shape, kind: K, sheet: SheetKind) -> Shape {
    let mut text = master.text.as_deref().cloned().unwrap_or_default();
    (text.properties, text.list_style) = (Arc::default(), Arc::default());
    let mut shape = Shape::placeholder(Placeholder::new(kind, footer_index(kind, sheet)), text);
    shape.name = master.name.clone();
    shape
}

impl SheetWriter<'_, '_> {
    /// The layouts that every master has.
    pub fn usual_layouts(
        mut self,
        master: &Sheet,
        places: &MasterPlaces,
        looks: &TextLooks,
        mut uri: impl FnMut() -> String,
    ) -> Vec<OldLayout> {
        let mut layouts = Vec::new();
        for (kind, name) in USUAL {
            let uri = uri();
            let mut own = places.usual(kind);
            let sheet = match crate::model::caption_layout(kind, &uri, name, places.size) {
                Some(sheet) => {
                    own.clear();
                    for shape in &sheet.shapes {
                        let Some(placeholder) = shape.placeholder.clone() else { continue };
                        let of = if placeholder.kind.is_title() { text_kind::TITLE } else { text_kind::BODY };
                        let bounds = shape.transform().map(|place| place.bounds);
                        own.push(LayoutPlace { placeholder, bounds, of });
                    }
                    sheet
                }
                None => self.layout(&uri, name, Some(kind), &own, looks),
            };
            let sheet = with_footers(sheet, master);
            layouts.push(OldLayout { kind: Ok(kind), sheet, places: own, is_own: false });
        }
        layouts
    }

    /// The layout for an arrangement that is not among the usual ones.
    pub fn arranged_layout(
        mut self,
        master: &Sheet,
        places: &MasterPlaces,
        looks: &TextLooks,
        arrangement: Arrangement,
        uri: &str,
    ) -> OldLayout {
        let own = places.arranged(&arrangement);
        let sheet = self.layout(uri, &arrangement.name(), arrangement.kind(), &own, looks);
        OldLayout { kind: Err(arrangement), sheet: with_footers(sheet, master), places: own, is_own: false }
    }

    fn layout(
        &mut self,
        uri: &str,
        name: &str,
        kind: Option<&str>,
        places: &[LayoutPlace],
        looks: &TextLooks,
    ) -> Sheet {
        self.sheet = Sheet::new(SheetKind::Layout, uri);
        self.sheet.name = name.to_owned();
        self.sheet.set_attribute("type", kind);
        self.sheet.set_attribute("preserve", Some("1"));
        for place in places {
            let (mut text, name) = prompt(place.placeholder.kind);
            if let Some(base) = base_of(place.of) {
                text.list_style = Arc::new(list_style(&looks.0[place.of], &looks.0[base], self));
            }
            if place.placeholder.is_vertical {
                Arc::make_mut(&mut text.properties).vertical = Some(VerticalText::EastAsian);
            }
            let mut shape = Shape::placeholder(place.placeholder.clone(), text);
            if let Some(bounds) = place.bounds {
                shape.set_transform(Some(Transform2D::new(bounds)));
                shape.properties_mut().geometry = Some(Geometry::rectangle());
            }
            self.sheet.add_shape(shape, name);
        }
        std::mem::replace(&mut self.sheet, Sheet::new(SheetKind::Layout, uri))
    }
}

/// Gives a layout the footers that its master has.
fn with_footers(mut sheet: Sheet, master: &Sheet) -> Sheet {
    for shape in &master.shapes {
        let Some(kind) = shape.placeholder.as_ref().map(|placeholder| placeholder.kind) else { continue };
        if kind.is_footer() && !sheet.has_placeholder(kind) {
            sheet.add_shape(footer_of(shape, kind, SheetKind::Layout), &shape.name);
        }
    }
    sheet
}

impl Arrangement {
    /// Whether a layout is the one for it.
    pub fn is_of(&self, layout: &OldLayout) -> bool {
        match (self.usual(), &layout.kind) {
            (Some(usual), Ok(kind)) => usual == *kind,
            (None, Err(other)) => self == other,
            _ => false,
        }
    }
}
