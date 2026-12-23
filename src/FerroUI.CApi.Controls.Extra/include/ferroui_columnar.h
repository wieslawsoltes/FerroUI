/* Columnar bulk memory-sharing shapes for large-data FerroUI controls (TreeDataGrid,
 * ItemsRepeater, Charts, LiveCharts; #2100, #2097).
 *
 * Contiguous struct-of-arrays columns avoid per-row FFI calls on million-row tables and chart
 * series, with monotonic generations, zero-copy borrowed read views and batched dirty ranges.
 */

#ifndef FERROUI_COLUMNAR_H
#define FERROUI_COLUMNAR_H

#include <stdbool.h>
#include <stdint.h>
#include "ferroui.h"
#include "ferroui_base.h"

/* Column element kinds passed to ferro_columnar_table_new. */
#define FERRO_COLUMNAR_KIND_I64 1
#define FERRO_COLUMNAR_KIND_F64 2
#define FERRO_COLUMNAR_KIND_BOOL 3
#define FERRO_COLUMNAR_KIND_UTF8 4

/* A zero-copy borrowed read view into one column of a columnar table, valid until the next
 * mutation of the table or ferro_opaque_release on its handle. */
typedef struct FerroColumnarView {
    const void* data;
    int64_t count;
    int64_t stride;
    uint64_t generation;
} FerroColumnarView;

/* A half-open row range [start, start + count) modified since the last dirty-range clear. */
typedef struct FerroColumnarRange {
    int64_t start;
    int64_t count;
} FerroColumnarRange;

#ifdef __cplusplus
extern "C" {
#endif

// Creates a columnar table with `column_count` typed columns (`FERRO_COLUMNAR_KIND_*`) and writes
// a reference counted handle to `out`; release it with ferro_opaque_release(). Returns FERRO_OK,
// or a negative status with the message in ferro_last_error(). Any thread.
FerroStatus ferro_columnar_table_new(const int32_t* kinds, int64_t column_count, FerroHandle* out);

// Writes the current row count of `table` to `out`. Returns FERRO_OK, or a negative status with
// the message in ferro_last_error(). Any thread.
FerroStatus ferro_columnar_table_row_count(FerroHandle table, int64_t* out);

// Writes the column count of `table` to `out`. Returns FERRO_OK, or a negative status with the
// message in ferro_last_error(). Any thread.
FerroStatus ferro_columnar_table_column_count(FerroHandle table, int64_t* out);

// Writes the current monotonic generation counter of `table` to `out`. Returns FERRO_OK, or a
// negative status with the message in ferro_last_error(). Any thread.
FerroStatus ferro_columnar_table_generation(FerroHandle table, uint64_t* out);

// Replaces all values of a FERRO_COLUMNAR_KIND_F64 column in one bulk copy, advancing the table
// generation and recording a dirty range. Returns FERRO_OK, or a negative status with the message
// in ferro_last_error(). Any thread.
FerroStatus ferro_columnar_table_set_f64_column(FerroHandle table, int64_t column, const double* values, int64_t count);

// Replaces all values of a FERRO_COLUMNAR_KIND_I64 column in one bulk copy, advancing the table
// generation and recording a dirty range. Returns FERRO_OK, or a negative status with the message
// in ferro_last_error(). Any thread.
FerroStatus ferro_columnar_table_set_i64_column(FerroHandle table, int64_t column, const int64_t* values, int64_t count);

// Replaces all values of a FERRO_COLUMNAR_KIND_BOOL column in one bulk copy, advancing the table
// generation and recording a dirty range. Returns FERRO_OK, or a negative status with the message
// in ferro_last_error(). Any thread.
FerroStatus ferro_columnar_table_set_bool_column(FerroHandle table, int64_t column, const bool* values, int64_t count);

// Replaces all UTF-8 strings of a FERRO_COLUMNAR_KIND_UTF8 column from one contiguous UTF-8 buffer
// (`bytes`, `bytes_length`) and `row_count + 1` non-decreasing byte offsets (`offsets[0] == 0`,
// `offsets[row_count] == bytes_length`). Returns FERRO_OK, or a negative status with the message
// in ferro_last_error(). Any thread.
FerroStatus ferro_columnar_table_set_utf8_column(FerroHandle table, int64_t column, const char* bytes, int64_t bytes_length, const int64_t* offsets, int64_t offsets_count);

// Writes a zero-copy borrowed read view of a FERRO_COLUMNAR_KIND_F64 column to `out`; valid until
// the next mutation or handle release. Returns FERRO_OK, or a negative status with the message in
// ferro_last_error(). Any thread.
FerroStatus ferro_columnar_table_view_f64_column(FerroHandle table, int64_t column, FerroColumnarView* out);

// Writes a zero-copy borrowed read view of a FERRO_COLUMNAR_KIND_I64 column to `out`; valid until
// the next mutation or handle release. Returns FERRO_OK, or a negative status with the message in
// ferro_last_error(). Any thread.
FerroStatus ferro_columnar_table_view_i64_column(FerroHandle table, int64_t column, FerroColumnarView* out);

// Writes a zero-copy borrowed read view of a FERRO_COLUMNAR_KIND_BOOL column to `out`; valid until
// the next mutation or handle release. Returns FERRO_OK, or a negative status with the message in
// ferro_last_error(). Any thread.
FerroStatus ferro_columnar_table_view_bool_column(FerroHandle table, int64_t column, FerroColumnarView* out);

// Copies the recorded dirty row ranges of `table` into `buffer` (writes total count to `count` and
// returns FERRO_BUFFER_TOO_SMALL when `capacity < count`). Returns FERRO_OK, or a negative status
// with the message in ferro_last_error(). Any thread.
FerroStatus ferro_columnar_table_dirty_ranges(FerroHandle table, FerroColumnarRange* buffer, int64_t capacity, int64_t* count);

// Clears all recorded dirty row ranges of `table`. Returns FERRO_OK, or a negative status with the
// message in ferro_last_error(). Any thread.
FerroStatus ferro_columnar_table_clear_dirty_ranges(FerroHandle table);

#ifdef __cplusplus
}
#endif

#endif /* FERROUI_COLUMNAR_H */
