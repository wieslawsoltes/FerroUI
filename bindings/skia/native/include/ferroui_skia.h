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
#define FERRO_SKIA_FLAG_NATIVE_PAINT     0x8000u
#define FERRO_SKIA_FLAG_REUSE_LAST_PAINT 0x4000u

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

typedef struct FerroSkiaRing {
    uint32_t layout;
    uint32_t capacity;
    uint8_t* buffer;
    uint32_t* write_pos;
    uint64_t* flush_count;
    uint64_t* op_count;
} FerroSkiaRing;

typedef struct FerroSkiaApiTable FerroSkiaApiTable;

const FerroSkiaApiTable* ferro_skia_api_table(void);
const FerroSkiaRing* ferro_skia_ring_init(uint32_t capacity);
int64_t ferro_skia_ring_flush(void* canvas);

#ifdef __cplusplus
}
#endif

#endif /* FERROUI_SKIA_H */
