//! Slicers: buttons above the cells that filter a table or pivot tables.

use std::sync::Arc;

/// What a slicer filters.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SlicerSource {
    /// A field of the records of pivot tables, by their number and its name. The tables that are
    /// filtered [name the slicer](crate::pivot::PivotTable::slicers).
    Pivot { cache: u32, field: Arc<str> },
    /// A column of a table, by their numbers.
    Table { table: u32, column: u32 },
}

/// How items without data show, which other filters leave no rows of.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CrossFilter {
    /// As all others.
    None,
    /// Pale, behind those with data.
    #[default]
    DataFirst,
    /// Pale, in their place.
    InPlace,
}

/// The filter of one or more slicers, and the order of its items.
#[derive(Clone, Debug, PartialEq)]
pub struct SlicerCache {
    /// The name in formulas and files, such as `Slicer_Region`.
    pub name: Arc<str>,
    /// The name of the field or the column.
    pub source_name: Arc<str>,
    pub source: SlicerSource,
    pub is_descending: bool,
    /// Names of months and days are sorted as a calendar has them.
    pub uses_custom_lists: bool,
    /// Values that the source has no more show too.
    pub shows_deleted: bool,
    pub cross_filter: CrossFilter,
    pub hides_items_without_data: bool,
}

impl SlicerCache {
    pub fn new(name: impl Into<Arc<str>>, source_name: &str, source: SlicerSource) -> Self {
        Self {
            name: name.into(),
            source_name: source_name.into(),
            source,
            is_descending: false,
            uses_custom_lists: true,
            shows_deleted: true,
            cross_filter: CrossFilter::default(),
            hides_items_without_data: false,
        }
    }
}

/// A slicer as it shows: a header, and buttons for the items below it. Its name is that of its drawing.
#[derive(Clone, Debug, PartialEq)]
pub struct Slicer {
    /// [`SlicerCache::name`]
    pub cache: Arc<str>,
    pub caption: Arc<str>,
    pub shows_header: bool,
    /// How many buttons are beside each other.
    pub columns: u32,
    /// The height of a button in EMU.
    pub row_height: i64,
    /// Such as `SlicerStyleLight1`; `None` for the usual one.
    pub style: Option<Arc<str>>,
    /// It cannot be moved or sized.
    pub is_position_locked: bool,
    /// The item that was at the top when the file was saved.
    pub first_item: u32,
}

impl Slicer {
    /// The height of a button that nothing says otherwise of: 19 points.
    pub const ROW_HEIGHT: i64 = 241_300;
    pub const MOST_COLUMNS: u32 = 20_000;

    pub fn new(cache: impl Into<Arc<str>>, caption: impl Into<Arc<str>>) -> Self {
        Self {
            cache: cache.into(),
            caption: caption.into(),
            shows_header: true,
            columns: 1,
            row_height: Self::ROW_HEIGHT,
            style: None,
            is_position_locked: false,
            first_item: 0,
        }
    }
}

/// A button of a slicer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SlicerItem {
    pub text: Arc<str>,
    /// Its place among the items of the field, or among the values of the column.
    pub place: usize,
    pub is_selected: bool,
    /// Other filters leave something of it.
    pub has_data: bool,
}
