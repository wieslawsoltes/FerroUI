//! The columns and the rows of a grid, which .NET describes and a splitter of FerroUI changes.

use crate::managed::status_of;
use ferroui_base::Ref;
use ferroui_capi::{object_of, FerroHandle, FerroStatus, FERRO_BAD_HANDLE, FERRO_NULL_POINTER};
use ferroui_controls::{ColumnDefinition, ColumnDefinitions, Grid, GridLength, GridUnitType, RowDefinition, RowDefinitions};

/// A column or a row of a grid: its size with its unit (0 automatic, 1 pixels, 2 a share), its limits and the size it has.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct FerroGridDefinition {
    pub size: f64,
    pub minimum: f64,
    pub maximum: f64,
    pub actual: f64,
    pub unit: i32,
}

fn unit_of(unit: i32) -> GridUnitType {
    match unit {
        0 => GridUnitType::Auto,
        1 => GridUnitType::Pixel,
        _ => GridUnitType::Star,
    }
}

fn grid_of(grid: FerroHandle) -> Option<Ref<Grid>> {
    object_of(grid)?.cast::<Grid>()
}

fn set_column(column: &ColumnDefinition, from: &FerroGridDefinition) {
    column.set_width(GridLength::new(from.size, unit_of(from.unit)));
    column.set_min_width(from.minimum);
    column.set_max_width(from.maximum);
}

fn set_row(row: &RowDefinition, from: &FerroGridDefinition) {
    row.set_height(GridLength::new(from.size, unit_of(from.unit)));
    row.set_min_height(from.minimum);
    row.set_max_height(from.maximum);
}

/// Gives a grid its columns, or with `rows` its rows. UI thread only.
///
/// # Safety
/// `definitions` points to `count` of them.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_grid_definitions(grid: FerroHandle, rows: bool, definitions: *const FerroGridDefinition, count: i32) -> FerroStatus {
    let Some(grid) = grid_of(grid) else {
        return FERRO_BAD_HANDLE;
    };
    let count = usize::try_from(count).unwrap_or_default();
    if count != 0 && definitions.is_null() {
        return FERRO_NULL_POINTER;
    }
    // SAFETY: the caller's; no array is needed for no definitions.
    let definitions = if count == 0 { &[][..] } else { unsafe { std::slice::from_raw_parts(definitions, count) } };
    status_of(|| {
        if rows {
            grid.set_row_definitions(RowDefinitions::from_items(definitions.iter().map(|from| {
                let row = RowDefinition::new();
                set_row(&row, from);
                row
            })));
        } else {
            grid.set_column_definitions(ColumnDefinitions::from_items(definitions.iter().map(|from| {
                let column = ColumnDefinition::new();
                set_column(&column, from);
                column
            })));
        }
    })
}

/// Changes a column or a row of a grid. UI thread only.
///
/// # Safety
/// `definition` points to one.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_grid_definition(grid: FerroHandle, rows: bool, index: i32, definition: *const FerroGridDefinition) -> FerroStatus {
    let Some(grid) = grid_of(grid) else {
        return FERRO_BAD_HANDLE;
    };
    if definition.is_null() {
        return FERRO_NULL_POINTER;
    }
    // SAFETY: the caller's.
    let (index, definition) = (usize::try_from(index).unwrap_or(usize::MAX), unsafe { *definition });
    status_of(|| {
        if rows {
            if let Some(row) = grid.row_definitions().try_get(index) {
                set_row(&row, &definition);
            }
        } else if let Some(column) = grid.column_definitions().try_get(index) {
            set_column(&column, &definition);
        }
    })
}

/// Has a column or a row of a grid share its size with those of the same `group` in the scope around it; none for no text.
/// UI thread only.
///
/// # Safety
/// `group` has `length` units of UTF-16.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_grid_group(grid: FerroHandle, rows: bool, index: i32, group: *const u16, length: i32) -> FerroStatus {
    let Some(grid) = grid_of(grid) else {
        return FERRO_BAD_HANDLE;
    };
    let length = usize::try_from(length).unwrap_or_default();
    // SAFETY: the caller's.
    let group = (length != 0 && !group.is_null()).then(|| String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(group, length) }));
    let index = usize::try_from(index).unwrap_or(usize::MAX);
    status_of(|| {
        if rows {
            if let Some(row) = grid.row_definitions().try_get(index) {
                row.set_shared_size_group(group.as_deref());
            }
        } else if let Some(column) = grid.column_definitions().try_get(index) {
            column.set_shared_size_group(group.as_deref());
        }
    })
}

/// Reads a column or a row of a grid, with the size the last layout gave it. False where there is none. UI thread only.
///
/// # Safety
/// `into` is writable.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_grid_read(grid: FerroHandle, rows: bool, index: i32, into: *mut FerroGridDefinition) -> bool {
    let (Some(grid), Ok(index)) = (grid_of(grid), usize::try_from(index)) else {
        return false;
    };
    let unit = |length: GridLength| match length.grid_unit_type() {
        GridUnitType::Auto => 0,
        GridUnitType::Pixel => 1,
        GridUnitType::Star => 2,
    };
    let read = if rows {
        grid.row_definitions().try_get(index).map(|row| FerroGridDefinition {
            size: row.height().value(),
            minimum: row.min_height(),
            maximum: row.max_height(),
            actual: row.actual_height(),
            unit: unit(row.height()),
        })
    } else {
        grid.column_definitions().try_get(index).map(|column| FerroGridDefinition {
            size: column.width().value(),
            minimum: column.min_width(),
            maximum: column.max_width(),
            actual: column.actual_width(),
            unit: unit(column.width()),
        })
    };
    let Some(read) = read.filter(|_| !into.is_null()) else {
        return false;
    };
    // SAFETY: the caller's.
    unsafe { *into = read };
    true
}
