//! Which rows and columns are on a page.

use crate::layout::Track;
use ferroui_spreadsheet_core::page::PageSetup;
use std::ops::Range;

/// The rows or the columns that are printed.
pub(super) struct Strip<'a> {
    pub track: &'a Track,
    pub range: Range<u32>,
    /// The ones that are repeated on every page behind them.
    pub titles: Option<Range<u32>>,
    /// The first ones of pages that were broken by hand.
    pub breaks: &'a [u32],
}

impl Strip<'_> {
    /// The titles of a page that begins with a row or column.
    pub fn titles_of(&self, first: u32) -> Option<Range<u32>> {
        self.titles.clone().filter(|titles| first >= titles.end)
    }

    /// The rows or columns of each page with `room` pixels. What is larger than a page is cut off.
    pub fn split(&self, room: i64) -> Vec<Range<u32>> {
        let (track, last) = (self.track, self.range.end.min(self.track.count()));
        let mut pages = Vec::new();
        let mut next =
            Some(self.range.start).filter(|first| track.size(*first) > 0).or_else(|| track.next_visible(self.range.start));
        while let Some(first) = next.filter(|first| *first < last) {
            let titles = self.titles_of(first).map_or(0..0, |titles| track.span(titles));
            let end_of_page = track.start(first) + (room - (titles.end - titles.start)).max(1);
            let end = if end_of_page >= track.end() { track.count() } else { track.at(end_of_page) };
            let mut end = end.clamp(first + 1, last);
            if let Some(at) = self.breaks.iter().copied().filter(|at| first < *at && *at < end).min() {
                end = at;
            }
            pages.push(first..end);
            next = if end < track.count() && track.size(end) == 0 { track.next_visible(end) } else { Some(end) };
        }
        pages
    }
}

/// The largest scale in percent, up to a limit, at which the pages are as wanted. Excel makes nothing
/// larger to fill them.
pub(super) fn fitted_percent(most: u32, fits: impl Fn(u32) -> bool) -> u32 {
    let (mut low, mut high) = (SMALLEST, most.max(SMALLEST));
    while low < high {
        let middle = (low + high).div_ceil(2);
        if fits(middle) {
            low = middle;
        } else {
            high = middle - 1;
        }
    }
    low
}

const SMALLEST: u32 = 10;

/// The percent of a worksheet that is not fitted to a number of pages.
pub(super) fn own_percent(page: &PageSetup) -> u32 {
    page.scale.clamp(SMALLEST, 400)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{Scale, SheetLayout};
    use ferroui_spreadsheet_core::worksheet::AxisEntry;
    use ferroui_spreadsheet_core::{SheetId, Worksheet};

    #[test]
    fn pages_are_full_and_follow_each_other() {
        let mut sheet = Worksheet::new(SheetId(1), "a");
        std::sync::Arc::make_mut(&mut sheet.rows).set(20, 29, AxisEntry { is_hidden: true, ..Default::default() });
        let layout = SheetLayout::new(&sheet, Scale { zoom: 1.0, density: 1.0, digit_width: 7.0 });
        let mut strip = Strip { track: &layout.rows, range: 0..45, titles: None, breaks: &[] };
        assert_eq!(strip.split(200), [0..10, 10..30, 30..40, 40..45]);
        assert_eq!(strip.split(5), (0..20).chain(30..45).map(|row| row..row + 1).collect::<Vec<_>>());
        strip.titles = Some(2..4);
        assert_eq!(strip.split(200), [0..10, 10..18, 18..36, 36..44, 44..45]);
        (strip.titles, strip.breaks) = (None, &[3, 30]);
        assert_eq!(strip.split(200), [0..3, 3..13, 13..30, 30..40, 40..45]);
    }

    #[test]
    fn the_largest_scale_that_fits_is_found() {
        assert_eq!(fitted_percent(100, |percent| percent <= 73), 73);
        assert_eq!(fitted_percent(100, |_| true), 100);
        assert_eq!(fitted_percent(100, |_| false), 10);
    }
}
