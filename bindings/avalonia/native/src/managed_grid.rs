//! The columns and the rows of a grid. Each is an object of .NET with its values in FerroUI; a grid gets the list.

use crate::managed::status_of;
use ferroui_base::{FerroObject, ObjectType, Ref};
use ferroui_capi::{handle_of, object_of, FerroHandle, FerroStatus, FERRO_BAD_HANDLE};
use ferroui_controls::{ColumnDefinition, ColumnDefinitions, Grid, GridLength, GridUnitType, RowDefinition, RowDefinitions};

fn grid_of(grid: FerroHandle) -> Option<Ref<Grid>> {
    object_of(grid)?.cast::<Grid>()
}

fn all_of<T: ObjectType>(handles: &[FerroHandle]) -> Option<Vec<Ref<T>>> {
    handles.iter().map(|handle| object_of(*handle)?.cast::<T>()).collect()
}

/// Gives a grid its columns, or with `rows` its rows. UI thread only.
///
/// # Safety
/// `definitions` points to `count` handles.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_grid_definitions(grid: FerroHandle, rows: bool, definitions: *const FerroHandle, count: i32) -> FerroStatus {
    let Some(grid) = grid_of(grid) else {
        return FERRO_BAD_HANDLE;
    };
    let handles = match usize::try_from(count) {
        Ok(count) if count > 0 && !definitions.is_null() => unsafe { std::slice::from_raw_parts(definitions, count) },
        _ => &[],
    };
    let (columns, rows) = if rows { (None, all_of::<RowDefinition>(handles)) } else { (all_of::<ColumnDefinition>(handles), None) };
    status_of(|| {
        if let Some(columns) = columns {
            grid.set_column_definitions(ColumnDefinitions::from_items(columns));
        }
        if let Some(rows) = rows {
            grid.set_row_definitions(RowDefinitions::from_items(rows));
        }
    })
}

/// Writes the columns of a grid, or with `rows` its rows, as handles .NET releases: how many there are; without room for them nothing is
/// written. UI thread only.
///
/// # Safety
/// `definitions` has room for `capacity` handles.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_grid_definitions_of(grid: FerroHandle, rows: bool, definitions: *mut FerroHandle, capacity: i32) -> i32 {
    let Some(grid) = grid_of(grid) else {
        return 0;
    };
    let found: Vec<Ref<FerroObject>> = if rows {
        grid.row_definitions().snapshot().iter().map(|row| row.clone().upcast()).collect()
    } else {
        grid.column_definitions().snapshot().iter().map(|column| column.clone().upcast()).collect()
    };
    if usize::try_from(capacity).is_ok_and(|capacity| capacity >= found.len()) && !definitions.is_null() {
        for (at, definition) in found.iter().enumerate() {
            // SAFETY: the caller's.
            unsafe { definitions.add(at).write(handle_of(definition.clone()).unwrap_or_default()) };
        }
    }
    found.len() as i32
}

/// Writes the sizes of the columns of a grid, or with `rows` of its rows, and their units (0 automatic, 1 pixels, 2 a share), as a
/// splitter leaves them: how many there are; without room for them nothing is written. UI thread only.
///
/// # Safety
/// `sizes` and `units` have room for `capacity` values.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_grid_sizes(grid: FerroHandle, rows: bool, sizes: *mut f64, units: *mut i32, capacity: i32) -> i32 {
    let Some(grid) = grid_of(grid) else {
        return 0;
    };
    let lengths: Vec<GridLength> = if rows {
        grid.row_definitions().snapshot().iter().map(|row| row.height()).collect()
    } else {
        grid.column_definitions().snapshot().iter().map(|column| column.width()).collect()
    };
    if usize::try_from(capacity).is_ok_and(|capacity| capacity >= lengths.len()) {
        for (at, length) in lengths.iter().enumerate() {
            let unit = match length.grid_unit_type() {
                GridUnitType::Auto => 0,
                GridUnitType::Pixel => 1,
                GridUnitType::Star => 2,
            };
            // SAFETY: the caller's.
            unsafe {
                sizes.add(at).write(length.value());
                units.add(at).write(unit);
            }
        }
    }
    lengths.len() as i32
}
