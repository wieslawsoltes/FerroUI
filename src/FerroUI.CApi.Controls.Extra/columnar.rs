//! Columnar bulk memory-sharing shapes for large-data controls (`TreeDataGrid`, `ItemsRepeater`,
//! `Charts`, `LiveCharts`; #2100, #2097).
//!
//! Large tables and series cross the C ABI as contiguous struct-of-arrays columns (one slice copy
//! per column instead of per-item FFI calls) with a monotonically increasing generation counter,
//! zero-copy borrowed read views (`FerroColumnarView`), and batched dirty-range tracking
//! (`FerroColumnarRange`). Tables are held behind generational opaque handles
//! (`ferroui_capi_base::opaque`), released with `ferro_opaque_release`.

use ferroui_capi::shim::{
    self, FerroHandle, FerroStatus, Outcome, FERRO_BUFFER_TOO_SMALL, FERRO_INVALID_ARGUMENT,
    FERRO_TYPE_MISMATCH,
};
use ferroui_capi_base::opaque;
use std::cell::RefCell;
use std::ffi::{c_char, c_void};

/// Column element kind: 64-bit signed integer (`int64_t`).
pub const FERRO_COLUMNAR_KIND_I64: i32 = 1;
/// Column element kind: 64-bit IEEE-754 floating-point number (`double`).
pub const FERRO_COLUMNAR_KIND_F64: i32 = 2;
/// Column element kind: C11 boolean (`bool`).
pub const FERRO_COLUMNAR_KIND_BOOL: i32 = 3;
/// Column element kind: packed UTF-8 text arena with `row_count + 1` monotonically non-decreasing byte offsets.
pub const FERRO_COLUMNAR_KIND_UTF8: i32 = 4;

/// A zero-copy borrowed view into a single column of a columnar table, valid until the next
/// mutation or handle release.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FerroColumnarView {
    pub data: *const c_void,
    pub count: i64,
    pub stride: i64,
    pub generation: u64,
}

/// A half-open range of rows (`[start, start + count)`) modified since the last dirty-range clear.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FerroColumnarRange {
    pub start: i64,
    pub count: i64,
}

enum ColumnStorage {
    I64(Vec<i64>),
    F64(Vec<f64>),
    Bool(Vec<bool>),
    Utf8 { bytes: Vec<u8>, offsets: Vec<usize> },
}

impl ColumnStorage {
    fn from_kind(kind: i32) -> Outcome<Self> {
        match kind {
            FERRO_COLUMNAR_KIND_I64 => Ok(Self::I64(Vec::new())),
            FERRO_COLUMNAR_KIND_F64 => Ok(Self::F64(Vec::new())),
            FERRO_COLUMNAR_KIND_BOOL => Ok(Self::Bool(Vec::new())),
            FERRO_COLUMNAR_KIND_UTF8 => Ok(Self::Utf8 {
                bytes: Vec::new(),
                offsets: vec![0],
            }),
            _ => Err(shim::fault(
                FERRO_INVALID_ARGUMENT,
                "unknown columnar column kind",
            )),
        }
    }

    fn len(&self) -> usize {
        match self {
            Self::I64(v) => v.len(),
            Self::F64(v) => v.len(),
            Self::Bool(v) => v.len(),
            Self::Utf8 { offsets, .. } => offsets.len().saturating_sub(1),
        }
    }
}

struct ColumnarTableInner {
    columns: Vec<ColumnStorage>,
    row_count: usize,
    generation: u64,
    dirty_ranges: Vec<FerroColumnarRange>,
}

/// Thread-local interior-mutable columnar table stored in `ferroui_capi_base::opaque`.
pub struct ColumnarTable {
    inner: RefCell<ColumnarTableInner>,
}

impl ColumnarTable {
    fn new(kinds: &[i32]) -> Outcome<Self> {
        let mut columns = Vec::with_capacity(kinds.len());
        for &kind in kinds {
            columns.push(ColumnStorage::from_kind(kind)?);
        }
        Ok(Self {
            inner: RefCell::new(ColumnarTableInner {
                columns,
                row_count: 0,
                generation: 1,
                dirty_ranges: Vec::new(),
            }),
        })
    }

    fn record_mutation(inner: &mut ColumnarTableInner, count: usize) {
        inner.row_count = inner.columns.iter().map(ColumnStorage::len).max().unwrap_or(0);
        inner.generation = inner.generation.saturating_add(1);
        let range = FerroColumnarRange {
            start: 0,
            count: count as i64,
        };
        if inner.dirty_ranges.last().copied() != Some(range) {
            inner.dirty_ranges.push(range);
        }
    }
}

fn column_index(column: i64, len: usize) -> Outcome<usize> {
    usize::try_from(column)
        .ok()
        .filter(|&idx| idx < len)
        .ok_or_else(|| shim::fault(FERRO_INVALID_ARGUMENT, "column index out of range"))
}

/// Creates a columnar table with `column_count` typed columns (`FERRO_COLUMNAR_KIND_*`).
/// Writes a reference counted handle to `out`; release it with `ferro_opaque_release`. Any thread.
#[no_mangle]
pub unsafe extern "C" fn ferro_columnar_table_new(
    kinds: *const i32,
    column_count: i64,
    out: *mut FerroHandle,
) -> FerroStatus {
    shim::run(|| {
        let out = unsafe { shim::out(out) }?;
        let slice = unsafe { shim::slice(kinds, column_count) }?;
        let table = ColumnarTable::new(slice)?;
        out.set(opaque::insert(table));
        Ok(())
    })
}

/// Writes the current row count of `table` to `out`. Any thread.
#[no_mangle]
pub unsafe extern "C" fn ferro_columnar_table_row_count(
    table: FerroHandle,
    out: *mut i64,
) -> FerroStatus {
    shim::run(|| {
        let out = unsafe { shim::out(out) }?;
        opaque::with::<ColumnarTable, _>(table, |t| {
            out.set(t.inner.borrow().row_count as i64);
            Ok(())
        })
    })
}

/// Writes the number of columns in `table` to `out`. Any thread.
#[no_mangle]
pub unsafe extern "C" fn ferro_columnar_table_column_count(
    table: FerroHandle,
    out: *mut i64,
) -> FerroStatus {
    shim::run(|| {
        let out = unsafe { shim::out(out) }?;
        opaque::with::<ColumnarTable, _>(table, |t| {
            out.set(t.inner.borrow().columns.len() as i64);
            Ok(())
        })
    })
}

/// Writes the current monotonic generation counter of `table` to `out`. Any thread.
#[no_mangle]
pub unsafe extern "C" fn ferro_columnar_table_generation(
    table: FerroHandle,
    out: *mut u64,
) -> FerroStatus {
    shim::run(|| {
        let out = unsafe { shim::out(out) }?;
        opaque::with::<ColumnarTable, _>(table, |t| {
            out.set(t.inner.borrow().generation);
            Ok(())
        })
    })
}

/// Replaces all values of `FERRO_COLUMNAR_KIND_F64` column `column` in one bulk copy, advancing
/// the table generation and recording a dirty range. Any thread.
#[no_mangle]
pub unsafe extern "C" fn ferro_columnar_table_set_f64_column(
    table: FerroHandle,
    column: i64,
    values: *const f64,
    count: i64,
) -> FerroStatus {
    shim::run(|| {
        let slice = unsafe { shim::slice(values, count) }?;
        opaque::with::<ColumnarTable, _>(table, |t| {
            let mut inner = t.inner.borrow_mut();
            let idx = column_index(column, inner.columns.len())?;
            let ColumnStorage::F64(dst) = &mut inner.columns[idx] else {
                return Err(shim::fault(
                    FERRO_TYPE_MISMATCH,
                    "column is not FERRO_COLUMNAR_KIND_F64",
                ));
            };
            dst.clear();
            dst.extend_from_slice(slice);
            ColumnarTable::record_mutation(&mut inner, slice.len());
            Ok(())
        })
    })
}

/// Replaces all values of `FERRO_COLUMNAR_KIND_I64` column `column` in one bulk copy, advancing
/// the table generation and recording a dirty range. Any thread.
#[no_mangle]
pub unsafe extern "C" fn ferro_columnar_table_set_i64_column(
    table: FerroHandle,
    column: i64,
    values: *const i64,
    count: i64,
) -> FerroStatus {
    shim::run(|| {
        let slice = unsafe { shim::slice(values, count) }?;
        opaque::with::<ColumnarTable, _>(table, |t| {
            let mut inner = t.inner.borrow_mut();
            let idx = column_index(column, inner.columns.len())?;
            let ColumnStorage::I64(dst) = &mut inner.columns[idx] else {
                return Err(shim::fault(
                    FERRO_TYPE_MISMATCH,
                    "column is not FERRO_COLUMNAR_KIND_I64",
                ));
            };
            dst.clear();
            dst.extend_from_slice(slice);
            ColumnarTable::record_mutation(&mut inner, slice.len());
            Ok(())
        })
    })
}

/// Replaces all values of `FERRO_COLUMNAR_KIND_BOOL` column `column` in one bulk copy, advancing
/// the table generation and recording a dirty range. Any thread.
#[no_mangle]
pub unsafe extern "C" fn ferro_columnar_table_set_bool_column(
    table: FerroHandle,
    column: i64,
    values: *const bool,
    count: i64,
) -> FerroStatus {
    shim::run(|| {
        let slice = unsafe { shim::slice(values, count) }?;
        opaque::with::<ColumnarTable, _>(table, |t| {
            let mut inner = t.inner.borrow_mut();
            let idx = column_index(column, inner.columns.len())?;
            let ColumnStorage::Bool(dst) = &mut inner.columns[idx] else {
                return Err(shim::fault(
                    FERRO_TYPE_MISMATCH,
                    "column is not FERRO_COLUMNAR_KIND_BOOL",
                ));
            };
            dst.clear();
            dst.extend_from_slice(slice);
            ColumnarTable::record_mutation(&mut inner, slice.len());
            Ok(())
        })
    })
}

/// Replaces all UTF-8 strings of `FERRO_COLUMNAR_KIND_UTF8` column `column` from a single
/// contiguous UTF-8 byte buffer (`bytes`, `bytes_length`) and `row_count + 1` monotonically
/// non-decreasing byte offsets (`offsets[0] == 0`, `offsets[row_count] == bytes_length`). Any thread.
#[no_mangle]
pub unsafe extern "C" fn ferro_columnar_table_set_utf8_column(
    table: FerroHandle,
    column: i64,
    bytes: *const c_char,
    bytes_length: i64,
    offsets: *const i64,
    offsets_count: i64,
) -> FerroStatus {
    shim::run(|| {
        let raw_bytes = unsafe { shim::slice(bytes.cast::<u8>(), bytes_length) }?;
        let text = std::str::from_utf8(raw_bytes)
            .map_err(|_| shim::fault(FERRO_INVALID_ARGUMENT, "columnar UTF-8 buffer is not valid UTF-8"))?;
        let raw_offsets = unsafe { shim::slice(offsets, offsets_count) }?;
        if raw_offsets.is_empty() {
            return Err(shim::fault(
                FERRO_INVALID_ARGUMENT,
                "UTF-8 offsets must contain at least one element (0)",
            ));
        }
        let mut parsed_offsets = Vec::with_capacity(raw_offsets.len());
        let mut prev = 0usize;
        for (i, &off) in raw_offsets.iter().enumerate() {
            let u = usize::try_from(off).map_err(|_| {
                shim::fault(FERRO_INVALID_ARGUMENT, "negative UTF-8 column offset")
            })?;
            if i == 0 && u != 0 {
                return Err(shim::fault(
                    FERRO_INVALID_ARGUMENT,
                    "first UTF-8 column offset must be 0",
                ));
            }
            if u < prev || u > text.len() || !text.is_char_boundary(u) {
                return Err(shim::fault(
                    FERRO_INVALID_ARGUMENT,
                    "UTF-8 column offsets must be non-decreasing UTF-8 char boundaries within bytes_length",
                ));
            }
            parsed_offsets.push(u);
            prev = u;
        }
        if prev != text.len() {
            return Err(shim::fault(
                FERRO_INVALID_ARGUMENT,
                "last UTF-8 column offset must equal bytes_length",
            ));
        }
        opaque::with::<ColumnarTable, _>(table, |t| {
            let mut inner = t.inner.borrow_mut();
            let idx = column_index(column, inner.columns.len())?;
            let ColumnStorage::Utf8 {
                bytes: dst_bytes,
                offsets: dst_offsets,
            } = &mut inner.columns[idx]
            else {
                return Err(shim::fault(
                    FERRO_TYPE_MISMATCH,
                    "column is not FERRO_COLUMNAR_KIND_UTF8",
                ));
            };
            dst_bytes.clear();
            dst_bytes.extend_from_slice(raw_bytes);
            *dst_offsets = parsed_offsets;
            let rows = dst_offsets.len().saturating_sub(1);
            ColumnarTable::record_mutation(&mut inner, rows);
            Ok(())
        })
    })
}

/// Returns a zero-copy borrowed read view (`data`, `count`, `stride = 8`, `generation`) of
/// `FERRO_COLUMNAR_KIND_F64` column `column`, valid until the next mutation or release. Any thread.
#[no_mangle]
pub unsafe extern "C" fn ferro_columnar_table_view_f64_column(
    table: FerroHandle,
    column: i64,
    out: *mut FerroColumnarView,
) -> FerroStatus {
    shim::run(|| {
        let out = unsafe { shim::out(out) }?;
        opaque::with::<ColumnarTable, _>(table, |t| {
            let inner = t.inner.borrow();
            let idx = column_index(column, inner.columns.len())?;
            let ColumnStorage::F64(src) = &inner.columns[idx] else {
                return Err(shim::fault(
                    FERRO_TYPE_MISMATCH,
                    "column is not FERRO_COLUMNAR_KIND_F64",
                ));
            };
            out.set(FerroColumnarView {
                data: if src.is_empty() {
                    std::ptr::null()
                } else {
                    src.as_ptr().cast()
                },
                count: src.len() as i64,
                stride: std::mem::size_of::<f64>() as i64,
                generation: inner.generation,
            });
            Ok(())
        })
    })
}

/// Returns a zero-copy borrowed read view (`data`, `count`, `stride = 8`, `generation`) of
/// `FERRO_COLUMNAR_KIND_I64` column `column`, valid until the next mutation or release. Any thread.
#[no_mangle]
pub unsafe extern "C" fn ferro_columnar_table_view_i64_column(
    table: FerroHandle,
    column: i64,
    out: *mut FerroColumnarView,
) -> FerroStatus {
    shim::run(|| {
        let out = unsafe { shim::out(out) }?;
        opaque::with::<ColumnarTable, _>(table, |t| {
            let inner = t.inner.borrow();
            let idx = column_index(column, inner.columns.len())?;
            let ColumnStorage::I64(src) = &inner.columns[idx] else {
                return Err(shim::fault(
                    FERRO_TYPE_MISMATCH,
                    "column is not FERRO_COLUMNAR_KIND_I64",
                ));
            };
            out.set(FerroColumnarView {
                data: if src.is_empty() {
                    std::ptr::null()
                } else {
                    src.as_ptr().cast()
                },
                count: src.len() as i64,
                stride: std::mem::size_of::<i64>() as i64,
                generation: inner.generation,
            });
            Ok(())
        })
    })
}

/// Returns a zero-copy borrowed read view (`data`, `count`, `stride = 1`, `generation`) of
/// `FERRO_COLUMNAR_KIND_BOOL` column `column`, valid until the next mutation or release. Any thread.
#[no_mangle]
pub unsafe extern "C" fn ferro_columnar_table_view_bool_column(
    table: FerroHandle,
    column: i64,
    out: *mut FerroColumnarView,
) -> FerroStatus {
    shim::run(|| {
        let out = unsafe { shim::out(out) }?;
        opaque::with::<ColumnarTable, _>(table, |t| {
            let inner = t.inner.borrow();
            let idx = column_index(column, inner.columns.len())?;
            let ColumnStorage::Bool(src) = &inner.columns[idx] else {
                return Err(shim::fault(
                    FERRO_TYPE_MISMATCH,
                    "column is not FERRO_COLUMNAR_KIND_BOOL",
                ));
            };
            out.set(FerroColumnarView {
                data: if src.is_empty() {
                    std::ptr::null()
                } else {
                    src.as_ptr().cast()
                },
                count: src.len() as i64,
                stride: std::mem::size_of::<bool>() as i64,
                generation: inner.generation,
            });
            Ok(())
        })
    })
}

/// Copies the recorded dirty row ranges of `table` into `buffer` (two-call pattern: writes the
/// total range count to `count` and returns `FERRO_BUFFER_TOO_SMALL` when `capacity < count`). Any thread.
#[no_mangle]
pub unsafe extern "C" fn ferro_columnar_table_dirty_ranges(
    table: FerroHandle,
    buffer: *mut FerroColumnarRange,
    capacity: i64,
    count: *mut i64,
) -> FerroStatus {
    shim::run(|| {
        let count_out = unsafe { shim::out(count) }?;
        if capacity < 0 {
            return Err(shim::fault(
                FERRO_INVALID_ARGUMENT,
                "dirty range buffer capacity must be non-negative",
            ));
        }
        opaque::with::<ColumnarTable, _>(table, |t| {
            let inner = t.inner.borrow();
            let total = inner.dirty_ranges.len();
            count_out.set(total as i64);
            if total == 0 {
                return Ok(());
            }
            if (capacity as usize) < total || buffer.is_null() {
                return Err(shim::fault(
                    FERRO_BUFFER_TOO_SMALL,
                    "buffer too small for columnar dirty ranges",
                ));
            }
            // SAFETY: caller provided a valid writable buffer of at least `total` elements.
            unsafe {
                std::ptr::copy_nonoverlapping(inner.dirty_ranges.as_ptr(), buffer, total);
            }
            Ok(())
        })
    })
}

/// Clears all recorded dirty row ranges of `table` after a consumer processes them. Any thread.
#[no_mangle]
pub extern "C" fn ferro_columnar_table_clear_dirty_ranges(table: FerroHandle) -> FerroStatus {
    shim::run(|| {
        opaque::with::<ColumnarTable, _>(table, |t| {
            t.inner.borrow_mut().dirty_ranges.clear();
            Ok(())
        })
    })
}
