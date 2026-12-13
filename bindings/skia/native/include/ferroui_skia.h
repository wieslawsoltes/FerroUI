/*
 * FerroUI Skia Shared-Memory C ABI (ferroui-skia-capi)
 * Uses FerroUI's own Skia build (skia-safe 0.153.3 + patched rust-skia-bindings).
 */
#ifndef FERROUI_SKIA_H
#define FERROUI_SKIA_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

#define FERRO_SKIA_API_TABLE_VERSION     2u
#define FERRO_SKIA_RING_LAYOUT           0x534B4941u /* 'SKIA' */
#define FERRO_SKIA_RING_DEFAULT_CAP      (256u * 1024u)
#define FERRO_SKIA_RING_MAX_CAP          (32u * 1024u * 1024u)
#define FERRO_SKIA_FLAG_NATIVE_PAINT     0x8000u
#define FERRO_SKIA_FLAG_REUSE_LAST_PAINT 0x4000u

/* Command ring opcodes */
#define SKOP_CLEAR            1u
#define SKOP_SAVE             2u
#define SKOP_SAVE_LAYER       3u
#define SKOP_RESTORE          4u
#define SKOP_RESTORE_TO_COUNT 5u
#define SKOP_TRANSLATE        6u
#define SKOP_SCALE            7u
#define SKOP_ROTATE           8u
#define SKOP_SKEW             9u
#define SKOP_CONCAT_M33       10u
#define SKOP_SET_MATRIX_M33   11u
#define SKOP_RESET_MATRIX     12u
#define SKOP_CLIP_RECT        13u
#define SKOP_CLIP_RRECT       14u
#define SKOP_CLIP_PATH        15u
#define SKOP_DRAW_COLOR       16u
#define SKOP_DRAW_RECT        17u
#define SKOP_DRAW_ROUND_RECT  18u
#define SKOP_DRAW_RRECT_RADII 19u
#define SKOP_DRAW_OVAL        20u
#define SKOP_DRAW_CIRCLE      21u
#define SKOP_DRAW_LINE        22u
#define SKOP_DRAW_ARC         23u
#define SKOP_DRAW_POINTS      24u
#define SKOP_DRAW_POLYLINE    25u
#define SKOP_DRAW_PATH        26u
#define SKOP_DRAW_IMAGE_AT    27u
#define SKOP_DRAW_IMAGE_RECT  28u
#define SKOP_DRAW_TEXT_UTF8   29u
#define SKOP_DRAW_TEXT_BLOB   30u
#define SKOP_DRAW_PICTURE     31u
#define SKOP_DRAW_REGION      32u
#define SKOP_DRAW_PAINT       33u
#define SKOP_DRAW_BITMAP      34u
#define SKOP_DRAW_BITMAP_RECT 35u

typedef struct FerroSkiaInlinePaint {
    uint32_t color;
    uint32_t flags;
    float stroke_width;
    float stroke_miter;
} FerroSkiaInlinePaint;

typedef struct FerroSkiaImageInfo {
    int32_t width;
    int32_t height;
    int32_t color_type;
    int32_t alpha_type;
    void* color_space;
} FerroSkiaImageInfo;

typedef struct FerroSkiaRect {
    float left, top, right, bottom;
} FerroSkiaRect;

typedef struct FerroSkiaIRect {
    int32_t left, top, right, bottom;
} FerroSkiaIRect;

typedef struct FerroSkiaSampling {
    int32_t max_aniso;
    int32_t use_cubic;
    float cubic_b;
    float cubic_c;
    int32_t filter;
    int32_t mipmap;
} FerroSkiaSampling;

typedef struct FerroSkiaFontMetrics {
    uint32_t flags;
    float top;
    float ascent;
    float descent;
    float bottom;
    float leading;
    float avg_char_width;
    float max_char_width;
    float x_min;
    float x_max;
    float x_height;
    float cap_height;
    float underline_thickness;
    float underline_position;
    float strikeout_thickness;
    float strikeout_position;
} FerroSkiaFontMetrics;

typedef struct FerroSkiaRing {
    uint32_t layout;
    uint32_t capacity;
    uint8_t* buffer;
    uint32_t* write_pos;
    uint64_t* flush_count;
    uint64_t* op_count;
} FerroSkiaRing;

typedef struct FerroSkiaApiTable {
    uint32_t version;
    uint32_t struct_size;

    /* Shared-memory command ring */
    const FerroSkiaRing* (*ring_init)(uint32_t capacity);
    int64_t (*ring_flush)(void* canvas);

    /* Surface */
    void* (*surface_new_raster)(const FerroSkiaImageInfo* info, size_t row_bytes);
    void* (*surface_new_raster_direct)(const FerroSkiaImageInfo* info, uint8_t* pixels, size_t row_bytes);
    void* (*surface_new_null)(int32_t width, int32_t height);
    void (*surface_destroy)(void* surface);
    void* (*surface_canvas)(void* surface);
    void* (*surface_snapshot)(void* surface);
    void* (*surface_snapshot_bounds)(void* surface, const FerroSkiaIRect* bounds);
    bool (*surface_peek_pixels)(void* surface, uint8_t** out_pixels, size_t* out_row_bytes, FerroSkiaImageInfo* out_info);
    bool (*surface_read_pixels)(void* surface, const FerroSkiaImageInfo* dst_info, uint8_t* dst_pixels, size_t dst_row_bytes, int32_t src_x, int32_t src_y);
    void (*surface_flush)(void* surface);
    bool (*surface_get_info)(void* surface, FerroSkiaImageInfo* out_info);

    /* Canvas queries & direct draws */
    int32_t (*canvas_save_count)(void* canvas);
    bool (*canvas_get_total_matrix)(void* canvas, float* out_m9);
    bool (*canvas_get_device_clip_bounds)(void* canvas, FerroSkiaIRect* out_rect);
    bool (*canvas_get_local_clip_bounds)(void* canvas, FerroSkiaRect* out_rect);
    bool (*canvas_quick_reject_rect)(void* canvas, const FerroSkiaRect* rect);
    bool (*canvas_quick_reject_path)(void* canvas, void* path);
    void (*canvas_discard)(void* canvas);
    void (*canvas_draw_rect_direct)(void* canvas, float l, float t, float r, float b, void* paint);
    void (*canvas_draw_circle_direct)(void* canvas, float cx, float cy, float radius, void* paint);

    /* Paint */
    void* (*paint_new)(void);
    void* (*paint_clone)(void* paint);
    void (*paint_destroy)(void* paint);
    void (*paint_reset)(void* paint);
    void (*paint_sync_pod)(void* paint, const FerroSkiaInlinePaint* pod);
    void (*paint_set_shader)(void* paint, void* shader);
    void (*paint_set_color_filter)(void* paint, void* cf);
    void (*paint_set_image_filter)(void* paint, void* imgf);
    void (*paint_set_mask_filter)(void* paint, void* mf);
    void (*paint_set_path_effect)(void* paint, void* pe);

    /* Path */
    void* (*path_new)(void);
    void* (*path_clone)(void* path);
    void (*path_destroy)(void* path);
    void (*path_reset)(void* path);
    void (*path_rewind)(void* path);
    void (*path_set_fill_type)(void* path, int32_t fill_type);
    int32_t (*path_get_fill_type)(void* path);
    void (*path_set_verbs_points)(void* path, int32_t fill_type, const uint8_t* verbs, int32_t verb_count, const float* points, int32_t point_count, const float* conic_weights, int32_t conic_count);
    void (*path_add_rect)(void* path, const FerroSkiaRect* rect, int32_t dir);
    void (*path_add_round_rect)(void* path, const FerroSkiaRect* rect, float rx, float ry, int32_t dir);
    void (*path_add_oval)(void* path, const FerroSkiaRect* rect, int32_t dir);
    void (*path_add_circle)(void* path, float cx, float cy, float r, int32_t dir);
    void (*path_add_arc)(void* path, const FerroSkiaRect* rect, float start_deg, float sweep_deg);
    void (*path_add_path)(void* dst, void* src, float dx, float dy, int32_t mode);
    void (*path_transform)(void* path, const float* m9);
    void (*path_offset)(void* path, float dx, float dy);
    bool (*path_contains)(void* path, float x, float y);
    void (*path_get_bounds)(void* path, FerroSkiaRect* out_rect);
    void (*path_compute_tight_bounds)(void* path, FerroSkiaRect* out_rect);
    int32_t (*path_point_count)(void* path);
    int32_t (*path_verb_count)(void* path);
    int32_t (*path_to_svg)(void* path, uint8_t* out_buf, int32_t cap);
    void* (*path_from_svg)(const char* svg, int32_t len);
    bool (*path_op)(void* p1, void* p2, int32_t op, void* out_path);

    /* Data */
    void* (*data_new_copy)(const uint8_t* bytes, size_t len);
    void* (*data_new_empty)(void);
    void (*data_destroy)(void* data);
    const uint8_t* (*data_get_ptr)(void* data);
    size_t (*data_get_size)(void* data);

    /* Image */
    void* (*image_from_raster_copy)(const FerroSkiaImageInfo* info, const uint8_t* pixels, size_t row_bytes);
    void* (*image_from_encoded)(const uint8_t* bytes, size_t len);
    void (*image_destroy)(void* img);
    bool (*image_get_info)(void* img, FerroSkiaImageInfo* out_info);
    bool (*image_peek_pixels)(void* img, const uint8_t** out_pixels, size_t* out_row_bytes, FerroSkiaImageInfo* out_info);
    bool (*image_read_pixels)(void* img, const FerroSkiaImageInfo* dst_info, uint8_t* dst_pixels, size_t dst_row_bytes, int32_t src_x, int32_t src_y);
    void* (*image_encode)(void* img, int32_t format, int32_t quality);
    void* (*image_subset)(void* img, const FerroSkiaIRect* rect);
    void* (*image_to_shader)(void* img, int32_t tmx, int32_t tmy, const FerroSkiaSampling* sampling, const float* local_m9);

    /* Bitmap */
    void* (*bitmap_new)(void);
    bool (*bitmap_alloc_pixels)(void* bmp, const FerroSkiaImageInfo* info, size_t row_bytes);
    void (*bitmap_destroy)(void* bmp);
    bool (*bitmap_get_info)(void* bmp, FerroSkiaImageInfo* out_info);
    uint8_t* (*bitmap_get_pixels)(void* bmp);
    size_t (*bitmap_get_row_bytes)(void* bmp);
    uint32_t (*bitmap_get_pixel)(void* bmp, int32_t x, int32_t y);
    void (*bitmap_erase)(void* bmp, uint32_t color);
    void* (*bitmap_decode)(const uint8_t* bytes, size_t len);
    void* (*bitmap_to_image)(void* bmp);
    void* (*bitmap_to_shader)(void* bmp, int32_t tmx, int32_t tmy, const FerroSkiaSampling* sampling, const float* local_m9);

    /* Shaders */
    void (*shader_destroy)(void* shader);
    void* (*shader_new_color)(uint32_t color);
    void* (*shader_new_linear_gradient)(float x0, float y0, float x1, float y1, const uint32_t* colors, const float* pos, int32_t count, int32_t tile_mode, const float* local_m9);
    void* (*shader_new_radial_gradient)(float cx, float cy, float radius, const uint32_t* colors, const float* pos, int32_t count, int32_t tile_mode, const float* local_m9);
    void* (*shader_new_sweep_gradient)(float cx, float cy, float start_deg, float end_deg, const uint32_t* colors, const float* pos, int32_t count, int32_t tile_mode, const float* local_m9);
    void* (*shader_new_two_point_conical_gradient)(float sx, float sy, float sr, float ex, float ey, float er, const uint32_t* colors, const float* pos, int32_t count, int32_t tile_mode, const float* local_m9);
    void* (*shader_new_compose)(void* dst, void* src, int32_t blend_mode);
    void* (*shader_with_local_matrix)(void* shader, const float* local_m9);

    /* Filters & PathEffect */
    void (*color_filter_destroy)(void* cf);
    void* (*color_filter_new_blend_mode)(uint32_t color, int32_t mode);
    void* (*color_filter_new_color_matrix)(const float* matrix_20);
    void* (*color_filter_new_lighting)(uint32_t mul, uint32_t add);
    void* (*color_filter_new_compose)(void* outer, void* inner);
    void* (*color_filter_new_luma)(void);
    void (*image_filter_destroy)(void* imgf);
    void* (*image_filter_new_blur)(float sx, float sy, int32_t tile_mode, void* input);
    void* (*image_filter_new_drop_shadow)(float dx, float dy, float sx, float sy, uint32_t color, bool shadow_only, void* input);
    void* (*image_filter_new_offset)(float dx, float dy, void* input);
    void* (*image_filter_new_color_filter)(void* cf, void* input);
    void* (*image_filter_new_compose)(void* outer, void* inner);
    void (*mask_filter_destroy)(void* mf);
    void* (*mask_filter_new_blur)(int32_t style, float sigma, bool respect_ctm);
    void (*path_effect_destroy)(void* pe);
    void* (*path_effect_new_dash)(const float* intervals, int32_t count, float phase);
    void* (*path_effect_new_corner)(float radius);
    void* (*path_effect_new_discrete)(float seg_len, float deviation, uint32_t seed);
    void* (*path_effect_new_compose)(void* outer, void* inner);
    void* (*path_effect_new_sum)(void* first, void* second);

    /* Fonts & Text */
    void* (*typeface_default)(void);
    void* (*typeface_from_family_name)(const char* family, int32_t len, int32_t weight, int32_t width, int32_t slant);
    void* (*typeface_from_data)(const uint8_t* bytes, size_t len, int32_t index);
    void (*typeface_destroy)(void* tf);
    int32_t (*typeface_family_name)(void* tf, uint8_t* out_buf, int32_t cap);
    int32_t (*typeface_glyph_count)(void* tf);
    int32_t (*typeface_units_per_em)(void* tf);
    uint16_t (*typeface_get_glyph)(void* tf, uint32_t codepoint);
    void* (*font_new)(void* tf, float size, float scale_x, float skew_x);
    void (*font_destroy)(void* font);
    void (*font_set_props)(void* font, float size, float scale_x, float skew_x, int32_t edging, int32_t hinting, bool subpixel, bool linear_metrics, bool embolden);
    float (*font_measure_text)(void* font, const char* utf8, int32_t len, void* paint, FerroSkiaRect* out_bounds);
    float (*font_get_metrics)(void* font, FerroSkiaFontMetrics* out_metrics);
    int32_t (*font_get_glyphs)(void* font, const char* utf8, int32_t len, uint16_t* out_glyphs, int32_t max_glyphs);
    void (*font_get_glyph_widths)(void* font, const uint16_t* glyphs, int32_t count, float* out_widths, void* paint);
    int32_t (*font_mgr_family_count)(void);
    int32_t (*font_mgr_family_name)(int32_t index, uint8_t* out_buf, int32_t cap);
    void* (*text_blob_create)(const char* utf8, int32_t len, void* font);
    void* (*text_blob_create_positioned)(const char* utf8, int32_t len, void* font, const float* xy_pairs, int32_t count);
    void (*text_blob_destroy)(void* blob);
    void (*text_blob_bounds)(void* blob, FerroSkiaRect* out_bounds);

    /* PictureRecorder & Picture */
    void* (*picture_recorder_new)(void);
    void (*picture_recorder_destroy)(void* rec);
    void* (*picture_recorder_begin)(void* rec, const FerroSkiaRect* bounds);
    void* (*picture_recorder_end)(void* rec);
    void (*picture_destroy)(void* pic);
    void (*picture_cull_rect)(void* pic, FerroSkiaRect* out_rect);

    /* Region & ColorSpace */
    void* (*region_new)(void);
    void (*region_destroy)(void* rgn);
    void (*region_set_empty)(void* rgn);
    bool (*region_set_rect)(void* rgn, const FerroSkiaIRect* rect);
    bool (*region_set_path)(void* rgn, void* path, void* clip);
    bool (*region_op_rect)(void* rgn, const FerroSkiaIRect* rect, int32_t op);
    bool (*region_op_region)(void* rgn, void* other, int32_t op);
    bool (*region_contains)(void* rgn, int32_t x, int32_t y);
    void (*region_get_bounds)(void* rgn, FerroSkiaIRect* out_rect);
    bool (*region_is_empty)(void* rgn);
    void* (*color_space_new_srgb)(void);
    void* (*color_space_new_srgb_linear)(void);
    void (*color_space_destroy)(void* cs);

    /* v2 additions (appended to preserve v1 binary prefix offsets) */
    void (*path_add_rrect_radii)(void* path, const FerroSkiaRect* rect, const float* radii_8, int32_t dir);
    void (*path_arc_to)(void* path, const FerroSkiaRect* oval, float start_deg, float sweep_deg, bool force_move_to);
    int32_t (*path_get_points)(void* path, float* out_xy, int32_t max_points);
    bool (*bitmap_scale_pixels)(void* src_bmp, void* dst_bmp, const FerroSkiaSampling* sampling);
    void (*canvas_draw_round_rect_difference)(void* canvas, const FerroSkiaRect* outer_rect, const float* outer_radii_8, const FerroSkiaRect* inner_rect, const float* inner_radii_8, void* paint);
    void (*canvas_clip_region)(void* canvas, void* rgn, int32_t op);
    void (*font_get_glyph_positions)(void* font, const uint16_t* glyphs, int32_t count, float* out_xy, float origin_x, float origin_y);
    bool (*typeface_get_style)(void* tf, int32_t* out_weight, int32_t* out_width, int32_t* out_slant);
    void* (*picture_recorder_begin_bbh)(void* rec, const FerroSkiaRect* bounds, bool use_rtree);
} FerroSkiaApiTable;

const FerroSkiaApiTable* ferro_skia_api_table(void);
const FerroSkiaRing* ferro_skia_ring_init(uint32_t capacity);
int64_t ferro_skia_ring_flush(void* canvas);

#ifdef __cplusplus
}
#endif

#endif /* FERROUI_SKIA_H */
