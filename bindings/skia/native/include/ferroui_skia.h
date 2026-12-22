/*
 * FerroUI Skia Shared-Memory C ABI v3 (ferroui-skia-capi)
 * Uses FerroUI's own Skia build (skia-safe 0.153.3 + patched rust-skia-bindings).
 * Covers SkiaSharp v3 (3.119.4), SkiaSharp v4 (4.159.0), Ganesh GPU, and Skia Graphite.
 */
#ifndef FERROUI_SKIA_H
#define FERROUI_SKIA_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

#define FERRO_SKIA_API_TABLE_VERSION     3u
#define FERRO_SKIA_RING_LAYOUT           0x534B4942u /* 'SKIB' (Ring v2 compact 4-byte header) */
#define FERRO_SKIA_RING_DEFAULT_CAP      (1024u * 1024u)
#define FERRO_SKIA_RING_MAX_CAP          (32u * 1024u * 1024u)
#define FERRO_SKIA_FLAG_NATIVE_PAINT     0x80u
#define FERRO_SKIA_FLAG_REUSE_LAST_PAINT 0x40u
#define FERRO_SKIA_FLAG_COLOR_ONLY       0x20u
#define FERRO_SKIA_FLAG_NO_PAINT         0x10u

/* Command ring v2 opcodes */
#define SKOP_CLEAR                 1u
#define SKOP_SAVE                  2u
#define SKOP_SAVE_LAYER            3u
#define SKOP_RESTORE               4u
#define SKOP_RESTORE_TO_COUNT      5u
#define SKOP_TRANSLATE             6u
#define SKOP_SCALE                 7u
#define SKOP_ROTATE_ORIGIN         8u
#define SKOP_SKEW                  9u
#define SKOP_CONCAT_M33            10u
#define SKOP_SET_MATRIX_M33        11u
#define SKOP_RESET_MATRIX          12u
#define SKOP_CLIP_RECT             13u
#define SKOP_CLIP_RRECT            14u
#define SKOP_CLIP_PATH             15u
#define SKOP_DRAW_COLOR            16u
#define SKOP_DRAW_RECT             17u
#define SKOP_DRAW_ROUND_RECT       18u
#define SKOP_DRAW_RRECT_RADII      19u
#define SKOP_DRAW_OVAL             20u
#define SKOP_DRAW_CIRCLE           21u
#define SKOP_DRAW_LINE             22u
#define SKOP_DRAW_ARC              23u
#define SKOP_DRAW_POINTS           24u
#define SKOP_DRAW_POLYLINE         25u
#define SKOP_DRAW_PATH             26u
#define SKOP_DRAW_IMAGE_AT         27u
#define SKOP_DRAW_IMAGE_RECT       28u
#define SKOP_DRAW_TEXT_UTF8        29u
#define SKOP_DRAW_TEXT_BLOB        30u
#define SKOP_DRAW_PICTURE          31u
#define SKOP_DRAW_REGION           32u
#define SKOP_DRAW_PAINT            33u
#define SKOP_DRAW_BITMAP           34u
#define SKOP_DRAW_BITMAP_RECT      35u
#define SKOP_ROTATE_PIVOT          36u
#define SKOP_SAVE_TRANSLATE        37u
#define SKOP_SAVE_TRANSLATE_ROTATE 38u
#define SKOP_DRAW_RAW_PATH         39u
#define SKOP_DRAW_DRRECT           40u
#define SKOP_CLIP_REGION           41u
#define SKOP_DRAW_VERTICES         42u
#define SKOP_DRAW_GLYPHS           43u
#define SKOP_DRAW_SURFACE          44u
#define SKOP_SAVE_TRANSLATE_SCALE  45u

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
    float top, ascent, descent, bottom, leading;
    float avg_char_width, max_char_width, x_min, x_max, x_height, cap_height;
    float underline_thickness, underline_position, strikeout_thickness, strikeout_position;
} FerroSkiaFontMetrics;

typedef struct FerroSkiaVariationAxis {
    uint32_t tag;
    float min, def, max;
    uint8_t hidden, _pad0, _pad1, _pad2;
} FerroSkiaVariationAxis;

typedef struct FerroSkiaVariationCoord {
    uint32_t axis;
    float value;
} FerroSkiaVariationCoord;

typedef struct FerroSkiaPaletteOverride {
    uint16_t index, _pad;
    uint32_t color;
} FerroSkiaPaletteOverride;

typedef struct FerroSkiaRuntimeUniformInfo {
    int32_t offset, size_in_bytes, count, uniform_type;
    uint32_t flags;
} FerroSkiaRuntimeUniformInfo;

typedef struct FerroSkiaGraphiteContextOptions {
    uint8_t disable_driver_correctness_workarounds;
    uint8_t require_ordered_recordings;
    uint8_t set_backend_labels;
    uint8_t _pad;
    int32_t internal_multisample_count;
    int64_t gpu_budget_in_bytes;
} FerroSkiaGraphiteContextOptions;

typedef struct FerroSkiaGraphiteVkTextureInfo {
    int32_t sample_count;
    uint8_t mipmapped, _pad0, _pad1, _pad2;
    uint32_t flags;
    int32_t format, image_tiling;
    uint32_t image_usage_flags;
    int32_t sharing_mode;
    uint32_t aspect_mask;
} FerroSkiaGraphiteVkTextureInfo;

typedef struct FerroSkiaGraphiteDawnBackendContext {
    void* instance;
    void* device;
    void* queue;
    uint8_t non_yielding, _pad0, _pad1, _pad2;
    uint32_t _pad3;
} FerroSkiaGraphiteDawnBackendContext;

typedef struct FerroSkiaGraphiteDawnTextureInfo {
    uint8_t sample_count, mipmapped, _pad0, _pad1;
    uint32_t format;
    uint32_t view_format;
    uint32_t aspect;
    uint64_t usage;
    uint32_t slice;
    uint32_t _pad2;
} FerroSkiaGraphiteDawnTextureInfo;

typedef struct FerroSkiaGraphiteInsertInfo {
    void* recording;
    void* target_surface;
    int32_t target_translation_x, target_translation_y;
    FerroSkiaIRect target_clip;
} FerroSkiaGraphiteInsertInfo;

typedef struct FerroSkiaGraphiteSubmitInfo {
    uint8_t sync, mark_boundary, _pad0, _pad1;
    uint32_t _pad2;
    uint64_t frame_id;
} FerroSkiaGraphiteSubmitInfo;

typedef struct FerroSkiaTransferFn {
    float g, a, b, c, d, e, f;
} FerroSkiaTransferFn;

typedef struct FerroSkiaRing {
    uint32_t layout;
    uint32_t capacity;
    uint8_t* buffer;
    uint32_t* write_pos;
    uint64_t* flush_count;
    uint64_t* op_count;
} FerroSkiaRing;

typedef const void* (*FerroSkiaGlGetProcFn)(void* ctx, const char* name);

typedef struct FerroSkiaApiTable FerroSkiaApiTable;

const FerroSkiaApiTable* ferro_skia_api_table(void);
const FerroSkiaRing* ferro_skia_ring_init(uint32_t capacity);
int64_t ferro_skia_ring_flush(void* canvas);

/* Skia Graphite Dawn (WebGPU) direct C exports */
bool ferro_skia_graphite_is_backend_available(int32_t backend);
void* ferro_skia_graphite_context_make_dawn(
    const FerroSkiaGraphiteDawnBackendContext* backend,
    const FerroSkiaGraphiteContextOptions* options);
bool ferro_skia_graphite_context_has_unfinished_gpu_work(void* ctx);
void* ferro_skia_graphite_backend_texture_make_dawn(void* wgpu_texture);
void* ferro_skia_graphite_backend_texture_make_dawn_with_info(
    int32_t width,
    int32_t height,
    const FerroSkiaGraphiteDawnTextureInfo* info,
    void* wgpu_texture);
void* ferro_skia_graphite_backend_texture_make_dawn_view(
    int32_t width,
    int32_t height,
    const FerroSkiaGraphiteDawnTextureInfo* info,
    void* wgpu_texture_view);

#ifdef __cplusplus
}
#endif

#endif /* FERROUI_SKIA_H */
