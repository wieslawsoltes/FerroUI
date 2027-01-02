//! Text from top to bottom: lines are laid out as usual in a room that is turned.

use crate::objects::{Area, Place};
use ferroui_geometry::Matrix;
use ferroui_word_model::TextDirection;

/// How the text of a page lies on it. Laid out, its first line is at the top, as always; on the
/// page it is at the right side, or at the left one for text from bottom to top.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Turn {
    upward: bool,
    /// The size of the page.
    width: f64,
    height: f64,
}

impl Turn {
    pub fn new(direction: TextDirection, width: f64, height: f64) -> Option<Self> {
        let turns = direction.turns();
        (turns != 0).then_some(Self {
            upward: turns != 1,
            width,
            height,
        })
    }

    /// Leads from the text to the page.
    pub fn matrix(&self) -> Matrix {
        if self.upward {
            Matrix::new(0.0, -1.0, 1.0, 0.0, 0.0, self.height)
        } else {
            Matrix::new(0.0, 1.0, -1.0, 0.0, self.width, 0.0)
        }
    }

    /// A point of the page as the text sees it.
    pub fn inward(&self, (x, y): (f64, f64)) -> (f64, f64) {
        if self.upward {
            (self.height - y, x)
        } else {
            (y, self.width - x)
        }
    }

    /// A point of the text on the page.
    pub fn outward(&self, (x, y): (f64, f64)) -> (f64, f64) {
        if self.upward {
            (y, self.height - x)
        } else {
            (self.width - y, x)
        }
    }

    pub fn area_inward(&self, area: Area) -> Area {
        around(
            self.inward((area.left, area.top)),
            self.inward((area.right, area.bottom)),
        )
    }

    fn area_outward(&self, area: Area) -> Area {
        around(
            self.outward((area.left, area.top)),
            self.outward((area.right, area.bottom)),
        )
    }

    /// The place of the page that floating objects are placed by: they stand upright.
    pub fn upright(&self, place: &Place) -> Place {
        Place {
            page: self.area_outward(place.page),
            margins: self.area_outward(place.margins),
            turn: None,
            ..place.clone()
        }
    }

    /// Leads from an upright object of a size to the text, in which the rectangle around it
    /// begins at the origin.
    pub fn stands(&self, (width, height): (f64, f64)) -> Matrix {
        if self.upward {
            Matrix::new(0.0, 1.0, -1.0, 0.0, height, 0.0)
        } else {
            Matrix::new(0.0, -1.0, 1.0, 0.0, 0.0, width)
        }
    }
}

fn around(one: (f64, f64), other: (f64, f64)) -> Area {
    Area {
        left: one.0.min(other.0),
        top: one.1.min(other.1),
        right: one.0.max(other.0),
        bottom: one.1.max(other.1),
    }
}

/// How a character stands in a line from top to bottom.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stand {
    /// It lies on its side, as letters do.
    Turned,
    Upright,
    /// Upright, in the other corner of its square: a full stop or a comma.
    Corner,
}

/// How a character of a text stands when East Asian text is upright.
pub(crate) fn stand(unit: u16) -> Stand {
    match unit {
        0x3001 | 0x3002 | 0xFF0C | 0xFF0E => Stand::Corner,
        // Brackets, dashes and waves follow the line.
        0x3008..=0x3011
        | 0x3014..=0x301B
        | 0x301C..=0x301F
        | 0x3030
        | 0x30FC
        | 0xFF08
        | 0xFF09
        | 0xFF0D
        | 0xFF1A
        | 0xFF1B
        | 0xFF1D
        | 0xFF3B
        | 0xFF3D
        | 0xFF3F
        | 0xFF5B..=0xFF60
        | 0xFF62
        | 0xFF63
        | 0xFFE3 => Stand::Turned,
        0x1100..=0x11FF
        | 0x2E80..=0x2FFF
        | 0x3000..=0xA4CF
        | 0xA960..=0xA97F
        | 0xAC00..=0xD7FF
        | 0xF900..=0xFAFF
        | 0xFE10..=0xFE1F
        | 0xFE30..=0xFE4F
        | 0xFF01..=0xFF60
        | 0xFFE0..=0xFFE7
        // The halves of characters behind the first plane: most are ideographs or pictures.
        | 0xD83C..=0xD87F => Stand::Upright,
        0x00A9 | 0x00AE | 0x2460..=0x24FF | 0x25A0..=0x27BF => Stand::Upright,
        _ => Stand::Turned,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_geometry::Point;

    #[test]
    fn a_turned_page_leads_there_and_back() {
        for direction in [TextDirection::TbRl, TextDirection::BtLr] {
            let turn = Turn::new(direction, 600.0, 800.0).unwrap();
            for point in [(0.0, 0.0), (10.0, 30.0), (600.0, 800.0)] {
                let there = turn.inward(point);
                assert_eq!(turn.outward(there), point);
                let on_page = turn.matrix().transform(Point::new(there.0, there.1));
                assert_eq!((on_page.x, on_page.y), point);
            }
            // An object of 40 by 20 stands upright in the text.
            let to_page = turn.stands((40.0, 20.0)) * turn.matrix();
            let (from, to) = (Point::new(0.0, 0.0), Point::new(40.0, 20.0));
            let (from, to) = (to_page.transform(from), to_page.transform(to));
            assert_eq!((to.x - from.x, to.y - from.y), (40.0, 20.0));
        }
        assert_eq!(Turn::new(TextDirection::LrTb, 1.0, 1.0), None);
    }

    #[test]
    fn letters_lie_and_ideographs_stand() {
        let stands: Vec<Stand> = "a漢。「ー가".encode_utf16().map(stand).collect();
        use Stand::*;
        assert_eq!(stands, [Turned, Upright, Corner, Turned, Turned, Upright]);
    }
}
