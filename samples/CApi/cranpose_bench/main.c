/* Direct C11 Cranpose benchmark suite over `ferroui.h` (Issue #2550, Epic #2549).
 * Implements Still Wall, Gauntlet (100% viewport fill, CharacterEllipsis, StackedLayers in
 * content > area), and Patchwork + Chat (O(1) ferro_panel_move_child, batched FrameEncoder
 * ScrollPatch, 6x4 TableBlock, 512-pt StreamGeometry Charts) in direct and shared-memory
 * atomic signal modes. */
#define _POSIX_C_SOURCE 200809L

#include <stdatomic.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

#include "ferroui.h"
#include "cranpose_data.h"

static inline int64_t now_ns(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (int64_t)ts.tv_sec * 1000000000LL + ts.tv_nsec;
}

static void check(FerroStatus rc, const char *ctx) {
    if (rc != FERRO_OK) {
        fprintf(stderr, "cranpose_c error (%d) in %s: %s\n", (int)rc, ctx, ferro_last_error());
        exit(1);
    }
}

static int64_t type_id(const char *name) {
    int64_t id = ferro_type_id(name, (int64_t)strlen(name));
    if (id <= 0) { fprintf(stderr, "unknown type %s\n", name); exit(1); }
    return id;
}

static int64_t prop_id(const char *name) {
    int64_t id = ferro_property_id(name, (int64_t)strlen(name));
    if (id <= 0) { fprintf(stderr, "unknown property %s\n", name); exit(1); }
    return id;
}

/* Cached type & property IDs (resolved once after ferro_headless_init) */
typedef struct {
    int64_t t_window, t_grid, t_stack, t_border, t_canvas, t_panel, t_wrap;
    int64_t t_text, t_image, t_button, t_scroller, t_brush, t_translate, t_rotate;
    int64_t p_content, p_bg, p_fg, p_text, p_font_size, p_font_weight, p_line_height;
    int64_t p_max_lines, p_wrapping, p_trimming, p_width, p_height, p_margin, p_padding;
    int64_t p_corner, p_border_brush, p_border_thick, p_box_shadow, p_clip, p_opacity;
    int64_t p_visible, p_orient, p_spacing, p_item_sp, p_line_sp, p_halign, p_valign;
    int64_t p_grid_row, p_grid_col, p_row_defs, p_col_defs, p_cleft, p_ctop, p_zindex;
    int64_t p_rtransform, p_x, p_y, p_angle, p_color, p_source, p_stretch;
    int64_t p_vscroll, p_hscroll, p_offset;
} Ids;

static Ids G;

static void init_ids(void) {
    G.t_window = type_id("Window"); G.t_grid = type_id("Grid");
    G.t_stack = type_id("StackPanel"); G.t_border = type_id("Border");
    G.t_canvas = type_id("Canvas"); G.t_panel = type_id("Panel");
    G.t_wrap = type_id("WrapPanel"); G.t_text = type_id("TextBlock");
    G.t_image = type_id("Image"); G.t_button = type_id("Button");
    G.t_scroller = type_id("ScrollViewer"); G.t_brush = type_id("SolidColorBrush");
    G.t_translate = type_id("TranslateTransform"); G.t_rotate = type_id("RotateTransform");

    G.p_content = prop_id("Content"); G.p_bg = prop_id("Background");
    G.p_fg = prop_id("Foreground"); G.p_text = prop_id("Text");
    G.p_font_size = prop_id("FontSize"); G.p_font_weight = prop_id("FontWeight");
    G.p_line_height = prop_id("LineHeight"); G.p_max_lines = prop_id("MaxLines");
    G.p_wrapping = prop_id("TextWrapping"); G.p_trimming = prop_id("TextTrimming");
    G.p_width = prop_id("Width"); G.p_height = prop_id("Height");
    G.p_margin = prop_id("Margin"); G.p_padding = prop_id("Padding");
    G.p_corner = prop_id("CornerRadius"); G.p_border_brush = prop_id("BorderBrush");
    G.p_border_thick = prop_id("BorderThickness"); G.p_box_shadow = prop_id("BoxShadow");
    G.p_clip = prop_id("ClipToBounds"); G.p_opacity = prop_id("Opacity");
    G.p_visible = prop_id("IsVisible"); G.p_orient = prop_id("Orientation");
    G.p_spacing = prop_id("Spacing"); G.p_item_sp = prop_id("ItemSpacing");
    G.p_line_sp = prop_id("LineSpacing"); G.p_halign = prop_id("HorizontalAlignment");
    G.p_valign = prop_id("VerticalAlignment"); G.p_grid_row = prop_id("Grid.Row");
    G.p_grid_col = prop_id("Grid.Column"); G.p_row_defs = prop_id("RowDefinitions");
    G.p_col_defs = prop_id("ColumnDefinitions"); G.p_cleft = prop_id("Canvas.Left");
    G.p_ctop = prop_id("Canvas.Top"); G.p_zindex = prop_id("ZIndex");
    G.p_rtransform = prop_id("RenderTransform"); G.p_x = prop_id("X");
    G.p_y = prop_id("Y"); G.p_angle = prop_id("Angle");
    G.p_color = prop_id("Color"); G.p_source = prop_id("Source");
    G.p_stretch = prop_id("Stretch"); G.p_vscroll = prop_id("VerticalScrollBarVisibility");
    G.p_hscroll = prop_id("HorizontalScrollBarVisibility"); G.p_offset = prop_id("Offset");
}

static inline void set_str(FerroHandle h, int64_t p, const char *s) {
    check(ferro_set_str(h, p, s, (int64_t)strlen(s)), "set_str");
}
static inline void set_str_n(FerroHandle h, int64_t p, const char *s, size_t n) {
    check(ferro_set_str(h, p, s, (int64_t)n), "set_str");
}
static inline void set_thickness(FerroHandle h, int64_t p, double l, double t, double r, double b) {
    FerroValue v;
    memset(&v, 0, sizeof v);
    v.kind = FERRO_VALUE_THICKNESS;
    v.data.thickness.left = l; v.data.thickness.top = t;
    v.data.thickness.right = r; v.data.thickness.bottom = b;
    check(ferro_set_value(h, p, &v), "set_thickness");
}
static inline void set_corner(FerroHandle h, double r) {
    char buf[32];
    int n = snprintf(buf, sizeof buf, "%.4g", r);
    check(ferro_set_str(h, G.p_corner, buf, (int64_t)n), "set_corner");
}
static FerroHandle make_brush(int64_t argb) {
    FerroHandle b = ferro_create(G.t_brush);
    FerroValue v;
    memset(&v, 0, sizeof v);
    v.kind = FERRO_VALUE_COLOR;
    v.data.integer = argb;
    check(ferro_set_value(b, G.p_color, &v), "brush_color");
    return b;
}

typedef struct {
    FerroHandle white, black, ink, body, muted, hairline, up, down, surface, top_bar, subtitle;
    FerroHandle wall_bg, layer_bg, nested_bg, pile_opaque, chat_bg, chat_user, chat_panel;
    FerroHandle palette[8], chip_bg[8], gradient_end[8], level_bg[2], pile_trans[8];
    int64_t draw_hairline, draw_palette[8], draw_chart_pens[8];
} Swatches;

static Swatches make_swatches(void) {
    Swatches s;
    s.white = make_brush(0xFFFFFFFFLL); s.black = make_brush(0xFF000000LL);
    s.ink = make_brush(0xFF0F172ALL); s.body = make_brush(0xFF334155LL);
    s.muted = make_brush(0xFF64748BLL); s.hairline = make_brush(0xFFE2E8F0LL);
    s.up = make_brush(0xFF15803DLL); s.down = make_brush(0xFFB91C1CLL);
    s.surface = make_brush(0xFFF1F5F9LL); s.top_bar = make_brush(0xFF0F172ALL);
    s.subtitle = make_brush(0xFF94A3B8LL); s.wall_bg = make_brush(WALL_BACKGROUND_ARGB);
    s.layer_bg = make_brush(0xC01E293BLL); s.nested_bg = make_brush(0xE6FFFFFFLL);
    s.pile_opaque = make_brush(PW_PILE_OPAQUE_ARGB); s.chat_bg = make_brush(CHAT_BG_ARGB);
    s.chat_user = make_brush(CHAT_USER_ARGB); s.chat_panel = make_brush(CHAT_PANEL_ARGB);
    s.draw_hairline = ferro_draw_brush(0xFFE2E8F0LL);
    for (int i = 0; i < 8; i++) {
        s.palette[i] = make_brush(PALETTE_ARGB[i]);
        s.chip_bg[i] = make_brush(CHIP_BG_ARGB[i]);
        s.gradient_end[i] = make_brush(GRADIENT_END_ARGB[i]);
        s.pile_trans[i] = make_brush((PALETTE_ARGB[i] & 0x00FFFFFFLL) | (PW_PILE_ALPHA << 24));
        s.draw_palette[i] = ferro_draw_brush(PALETTE_ARGB[i]);
        s.draw_chart_pens[i] = ferro_draw_pen(PALETTE_ARGB[i], PW_CHART_STROKE);
    }
    s.level_bg[0] = make_brush(LEVEL_BG_ARGB[0]);
    s.level_bg[1] = make_brush(LEVEL_BG_ARGB[1]);
    return s;
}

static FerroHandle make_text(double sz, FerroHandle fg, bool bold) {
    FerroHandle tb = ferro_create(G.t_text);
    check(ferro_set_f64(tb, G.p_font_size, sz), "font_size");
    check(ferro_set_handle(tb, G.p_fg, fg), "fg");
    if (bold) set_str(tb, G.p_font_weight, "Bold");
    return tb;
}

static FerroHandle make_paragraph(double sz, FerroHandle fg, int64_t max_lines, bool bold) {
    FerroHandle tb = make_text(sz, fg, bold);
    check(ferro_set_f64(tb, G.p_line_height, sz * 1.4), "lh");
    check(ferro_set_i64(tb, G.p_max_lines, max_lines), "ml");
    check(ferro_set_i64(tb, G.p_wrapping, WRAP_WRAP), "wrap");
    set_str(tb, G.p_trimming, "CharacterEllipsis");
    return tb;
}

static FerroHandle make_top_bar(const Swatches *sw, const char *title_txt) {
    FerroHandle t = make_text(16.0, sw->white, true); set_str(t, G.p_text, title_txt);
    FerroHandle sub = make_text(11.0, sw->subtitle, false); set_str(sub, G.p_text, "FerroUI C11 Direct C ABI");
    FerroHandle col = ferro_create(G.t_stack);
    check(ferro_set_i64(col, G.p_valign, 2), "valign"); /* Center = 2 */
    check(ferro_add_child(col, t), "add"); check(ferro_add_child(col, sub), "add");
    FerroHandle bar = ferro_create(G.t_border);
    check(ferro_set_f64(bar, G.p_height, 56.0), "h");
    check(ferro_set_handle(bar, G.p_bg, sw->top_bar), "bg");
    set_thickness(bar, G.p_padding, 16.0, 0.0, 16.0, 0.0);
    check(ferro_add_child(bar, col), "add");
    ferro_release(t); ferro_release(sub); ferro_release(col);
    return bar;
}

/* Shared-memory atomic signal helper */
static const FerroSignalTable *SIG_TBL = NULL;
static inline void sig_store_f64(int64_t slot, double v) {
    uint64_t bits;
    memcpy(&bits, &v, sizeof bits);
    atomic_store_explicit((_Atomic uint64_t *)&SIG_TBL->values[slot], bits, memory_order_release);
    atomic_fetch_or_explicit((_Atomic uint64_t *)&SIG_TBL->dirty[(size_t)slot >> 6],
                             1ULL << ((size_t)slot & 63), memory_order_release);
}

/* Zero-copy 8-byte aligned binary FrameEncoder (used for batched ScrollPatch) */
typedef struct { uint8_t *buf; size_t len, cap; } FrameEnc;
static void fe_reserve(FrameEnc *e, size_t extra) {
    if (e->len + extra <= e->cap) return;
    size_t nc = e->cap ? e->cap * 2 : 16384;
    while (nc < e->len + extra) nc *= 2;
    e->buf = (uint8_t *)realloc(e->buf, nc);
    e->cap = nc;
}
static inline void fe_u32(FrameEnc *e, uint32_t v) { fe_reserve(e, 4); memcpy(e->buf + e->len, &v, 4); e->len += 4; }
static inline void fe_u64(FrameEnc *e, uint64_t v) { fe_reserve(e, 8); memcpy(e->buf + e->len, &v, 8); e->len += 8; }
static inline void fe_open(FrameEnc *e, int64_t tid, int64_t key) { fe_u32(e, 1); fe_u32(e, 24); fe_u64(e, (uint64_t)tid); fe_u64(e, (uint64_t)key); }
static inline void fe_close(FrameEnc *e) { fe_u32(e, 2); fe_u32(e, 8); }
static inline void fe_f64(FrameEnc *e, int64_t p, double v) { uint64_t b; memcpy(&b, &v, 8); fe_u32(e, 4); fe_u32(e, 24); fe_u64(e, (uint64_t)p); fe_u64(e, b); }
static inline void fe_i64(FrameEnc *e, int64_t p, int64_t v) { fe_u32(e, 5); fe_u32(e, 24); fe_u64(e, (uint64_t)p); fe_u64(e, (uint64_t)v); }
static inline void fe_bool(FrameEnc *e, int64_t p, bool v) { fe_u32(e, 6); fe_u32(e, 24); fe_u64(e, (uint64_t)p); fe_u64(e, v ? 1ULL : 0ULL); }
static inline void fe_text(FrameEnc *e, int64_t p, const char *s) {
    size_t n = strlen(s), padded = (n + 7u) & ~7u;
    fe_reserve(e, 24 + padded);
    fe_u32(e, 3); fe_u32(e, (uint32_t)(24 + padded));
    fe_u64(e, (uint64_t)p); fe_u64(e, (uint64_t)n);
    memcpy(e->buf + e->len, s, n);
    if (padded > n) memset(e->buf + e->len + n, 0, padded - n);
    e->len += padded;
}

/* Custom controls: Bar, Sparkline, Charts */
typedef struct {
    int kind;
    double radius;
    int64_t track_brush, fill_brush;
    int32_t base_cents, swing_cents, step, phase, card, frame;
} BarInst;

typedef struct {
    int32_t card, frame;
    int64_t fill_brush, line_pen;
} SparkInst;

typedef struct {
    FerroHandle *geoms;
    int64_t *pens;
    int count;
} ChartsInst;

static FerroStatus bar_render(void *data, FerroHandle obj, int64_t ctx) {
    BarInst *st = (BarInst *)data;
    if (!st) return FERRO_OK;
    double bw = ferro_layout_bounds_width(obj), bh = ferro_layout_bounds_height(obj);
    if (bw <= 0.0 || bh <= 0.0) return FERRO_OK;
    double share = st->kind == 0
        ? cp_ticker_share(st->base_cents, st->swing_cents, st->step, st->phase, st->frame)
        : (double)cp_progress_permille(st->card, st->frame) / 1000.0;
    FerroStatus rc = ferro_draw_rect(ctx, 0, 0, bw, bh, st->radius, st->radius, st->track_brush, 0);
    if (rc != FERRO_OK) return rc;
    double fw = bw * share;
    if (fw > 0.0) return ferro_draw_rect(ctx, 0, 0, fw, bh, st->radius, st->radius, st->fill_brush, 0);
    return FERRO_OK;
}

static FerroStatus spark_render(void *data, FerroHandle obj, int64_t ctx) {
    SparkInst *st = (SparkInst *)data;
    if (!st) return FERRO_OK;
    double w = ferro_layout_bounds_width(obj), h = ferro_layout_bounds_height(obj);
    if (w <= 0.0 || h <= 0.0) return FERRO_OK;
    double step = w / (double)(SPARK_POINTS - 1);
    int64_t ab = ferro_path_begin(FERRO_FILL_NONZERO);
    int64_t sb = ferro_path_begin(FERRO_FILL_NONZERO);
    if (ab <= 0 || sb <= 0) return FERRO_OK;
    ferro_path_figure(ab, 0.0, h, true);
    for (int i = 0; i < SPARK_POINTS; i++) {
        double px = (double)i * step;
        double py = h * (1.0 - cp_spark_value(st->card, i, st->frame));
        ferro_path_line_to(ab, px, py);
        if (i == 0) ferro_path_figure(sb, px, py, false);
        else ferro_path_line_to(sb, px, py);
    }
    ferro_path_line_to(ab, w, h);
    ferro_path_end_figure(ab, true);
    ferro_path_end_figure(sb, false);
    FerroHandle ag = ferro_path_finish(ab), sg = ferro_path_finish(sb);
    if (ag) { ferro_draw_geometry(ctx, ag, st->fill_brush, 0); ferro_release(ag); }
    if (sg) { ferro_draw_geometry(ctx, sg, 0, st->line_pen); ferro_release(sg); }
    return FERRO_OK;
}

static FerroStatus charts_render(void *data, FerroHandle obj, int64_t ctx) {
    (void)obj;
    ChartsInst *st = (ChartsInst *)data;
    if (!st) return FERRO_OK;
    for (int i = 0; i < st->count; i++) {
        if (st->geoms[i]) ferro_draw_geometry(ctx, st->geoms[i], 0, st->pens[i]);
    }
    return FERRO_OK;
}

typedef struct {
    int64_t bar_cls, bar_frame_prop;
    int64_t spark_cls, spark_frame_prop;
    int64_t charts_cls;
} CustomClasses;

static CustomClasses register_classes(void) {
    CustomClasses c;
    c.bar_cls = ferro_class_register("C11CranposeBar", 14, FERRO_BASE_CONTROL);
    c.bar_frame_prop = ferro_property_register(c.bar_cls, "Frame", 5, FERRO_SIGNAL_I64, 0.0, "", FERRO_PROPERTY_AFFECTS_RENDER);
    check(ferro_class_on_render(c.bar_cls, bar_render), "bar_render");
    c.spark_cls = ferro_class_register("C11CranposeSparkline", 20, FERRO_BASE_CONTROL);
    c.spark_frame_prop = ferro_property_register(c.spark_cls, "Frame", 5, FERRO_SIGNAL_I64, 0.0, "", FERRO_PROPERTY_AFFECTS_RENDER);
    check(ferro_class_on_render(c.spark_cls, spark_render), "spark_render");
    c.charts_cls = ferro_class_register("C11CranposeCharts", 17, FERRO_BASE_CONTROL);
    check(ferro_class_on_render(c.charts_cls, charts_render), "charts_render");
    return c;
}

typedef struct { FerroHandle border, label, value, spot; } TileHandles;

static TileHandles make_tile(const Swatches *sw, double w, double h, double text_h, double pad, FerroHandle bg, int32_t idx, bool keep) {
    FerroHandle lbl = make_text(text_h * 0.30, sw->white, true);
    FerroHandle val = make_text(text_h * 0.26, sw->white, false);
    double dot = text_h * 0.22;
    FerroHandle spot = ferro_create(G.t_border);
    check(ferro_set_f64(spot, G.p_width, dot), "w"); check(ferro_set_f64(spot, G.p_height, dot), "h");
    set_corner(spot, dot * 0.5); check(ferro_set_i64(spot, G.p_valign, 2), "va");
    FerroHandle line = ferro_create(G.t_stack);
    check(ferro_set_i64(line, G.p_orient, ORIENT_HORIZONTAL), "o"); check(ferro_set_f64(line, G.p_spacing, dot * 0.5), "sp");
    check(ferro_add_child(line, spot), "add"); check(ferro_add_child(line, val), "add");
    FerroHandle content = ferro_create(G.t_stack);
    check(ferro_add_child(content, lbl), "add"); check(ferro_add_child(content, line), "add");
    FerroHandle b = ferro_create(G.t_border);
    check(ferro_set_f64(b, G.p_width, w), "w"); check(ferro_set_f64(b, G.p_height, h), "h");
    set_corner(b, WALL_CORNER); set_thickness(b, G.p_padding, pad, pad, pad, pad);
    check(ferro_set_bool(b, G.p_clip, true), "clip");
    if (bg) check(ferro_set_handle(b, G.p_bg, bg), "bg");
    check(ferro_add_child(b, content), "add");
    if (idx >= 0) {
        char lb[8], vb[8]; cp_wall_label(idx, lb); cp_wall_value(idx, vb);
        set_str_n(lbl, G.p_text, lb, 5); set_str_n(val, G.p_text, vb, 3);
        check(ferro_set_handle(spot, G.p_bg, sw->chip_bg[(idx / 8) % 8]), "spot");
    }
    ferro_release(line); ferro_release(content);
    TileHandles th = { b, keep ? lbl : 0, keep ? val : 0, keep ? spot : 0 };
    if (!keep) { ferro_release(lbl); ferro_release(val); ferro_release(spot); }
    return th;
}

static void bind_tile(const Swatches *sw, TileHandles th, int32_t idx, FerroHandle bg) {
    char lb[8], vb[8]; cp_wall_label(idx, lb); cp_wall_value(idx, vb);
    set_str_n(th.label, G.p_text, lb, 5); set_str_n(th.value, G.p_text, vb, 3);
    check(ferro_set_handle(th.spot, G.p_bg, sw->chip_bg[(idx / 8) % 8]), "spot");
    if (bg) check(ferro_set_handle(th.border, G.p_bg, bg), "bg");
}

/* ==================== SCREEN 1: STILL WALL ==================== */
typedef struct {
    FerroHandle root, clock, cursor_shift;
    int columns, tiles;
    double tw, th;
    bool use_signals;
    int64_t slot_clock, slot_x, slot_y;
} WallScreen;

static void wall_on_frame(WallScreen *s, int32_t frame) {
    char clk[24];
    int n = snprintf(clk, sizeof clk, "frame %06d", frame);
    int32_t ci = cp_wall_cursor(frame, s->tiles);
    double cx = WALL_GAP + (double)(ci % s->columns) * (s->tw + WALL_GAP);
    double cy = WALL_GAP + (double)(ci / s->columns) * (s->th + WALL_GAP);
    if (s->use_signals) {
        check(ferro_signal_set_str(s->slot_clock, clk, (int64_t)n), "sig_clk");
        sig_store_f64(s->slot_x, cx);
        sig_store_f64(s->slot_y, cy);
        ferro_signals_apply();
    } else {
        check(ferro_set_str(s->clock, G.p_text, clk, (int64_t)n), "clk");
        check(ferro_set_f64(s->cursor_shift, G.p_x, cx), "cx");
        check(ferro_set_f64(s->cursor_shift, G.p_y, cy), "cy");
    }
}

static WallScreen wall_build(const Swatches *sw, int tier, bool use_signals) {
    WallScreen s; memset(&s, 0, sizeof s);
    cp_wall_tier(tier, &s.tw, &s.th);
    s.columns = cp_wall_fit(WALL_WIDTH, s.tw);
    int rows = cp_wall_fit(WALL_HEIGHT, s.th);
    s.tiles = s.columns * rows;
    s.use_signals = use_signals;

    s.clock = make_text(WALL_CLOCK_TEXT, sw->white, false);
    set_thickness(s.clock, G.p_margin, 8.0, 0.0, 8.0, 0.0);
    check(ferro_set_i64(s.clock, G.p_valign, 2), "va");
    check(ferro_set_i64(s.clock, G.p_grid_row, 1), "gr");

    FerroHandle wall = ferro_create(G.t_canvas);
    check(ferro_set_bool(wall, G.p_clip, true), "clip");
    check(ferro_set_i64(wall, G.p_grid_row, 2), "gr");
    double pad = s.th * 0.06;
    for (int32_t i = 0; i < s.tiles; i++) {
        TileHandles t = make_tile(sw, s.tw, s.th, s.th, pad, sw->palette[i % 8], i, false);
        double ox = WALL_GAP + (double)(i % s.columns) * (s.tw + WALL_GAP);
        double oy = WALL_GAP + (double)(i / s.columns) * (s.th + WALL_GAP);
        check(ferro_set_f64(t.border, G.p_cleft, ox), "cl");
        check(ferro_set_f64(t.border, G.p_ctop, oy), "ct");
        check(ferro_add_child(wall, t.border), "add");
        ferro_release(t.border);
    }

    s.cursor_shift = ferro_create(G.t_translate);
    FerroHandle cur = ferro_create(G.t_border);
    check(ferro_set_f64(cur, G.p_width, s.tw), "w"); check(ferro_set_f64(cur, G.p_height, s.th), "h");
    set_corner(cur, WALL_CORNER);
    check(ferro_set_handle(cur, G.p_border_brush, sw->white), "bb");
    set_thickness(cur, G.p_border_thick, WALL_CURSOR_WIDTH, WALL_CURSOR_WIDTH, WALL_CURSOR_WIDTH, WALL_CURSOR_WIDTH);
    check(ferro_set_handle(cur, G.p_rtransform, s.cursor_shift), "rt");
    check(ferro_add_child(wall, cur), "add");
    ferro_release(cur);

    s.root = ferro_create(G.t_grid);
    check(ferro_set_handle(s.root, G.p_bg, sw->wall_bg), "bg");
    set_str(s.root, G.p_row_defs, "56,24,*");
    FerroHandle top = make_top_bar(sw, "Still wall");
    check(ferro_add_child(s.root, top), "add");
    check(ferro_add_child(s.root, s.clock), "add");
    check(ferro_add_child(s.root, wall), "add");
    ferro_release(top); ferro_release(wall);

    if (use_signals) {
        SIG_TBL = ferro_signal_table(64);
        s.slot_clock = ferro_signal_new(FERRO_SIGNAL_TEXT);
        s.slot_x = ferro_signal_new(FERRO_SIGNAL_F64);
        s.slot_y = ferro_signal_new(FERRO_SIGNAL_F64);
        ferro_signal_bind(s.slot_clock, s.clock, G.p_text);
        ferro_signal_bind(s.slot_x, s.cursor_shift, G.p_x);
        ferro_signal_bind(s.slot_y, s.cursor_shift, G.p_y);
    }
    wall_on_frame(&s, 0);
    return s;
}

/* ==================== SCREEN 2: GAUNTLET ==================== */
typedef struct {
    CpTicker q;
    FerroHandle price, change, bar_obj;
    BarInst *bar;
    bool was_up;
} TickerH;

typedef struct {
    FerroHandle avatar, title, subtitle, body, prog_obj, percent, spark_obj;
    FerroHandle chip_b[3], chip_t[3], stat[3], badge, badge_tilt;
    BarInst *prog;
    SparkInst *spark;
    bool badge_visible;
    int32_t card;
} CardH;

typedef struct { FerroHandle root; CardH *cards; int n_cards; } CardRowH;
typedef struct { FerroHandle border, text; int remaining, chip_idx; } ClusterChipH;
typedef struct { FerroHandle root; ClusterChipH *chips; int n_chips; } ClusterRowH;
typedef struct {
    int layer;
    FerroHandle tilt, shift, nested_tilt;
    int64_t slot_tilt, slot_x, slot_y, slot_nested;
} LayerH;

typedef struct {
    FerroHandle root, content, list_shift;
    double scale;
    CpGauntletTier tier;
    CustomClasses cls;
    TickerH *tickers; int n_tickers;
    CardRowH *card_rows; int n_card_rows;
    ClusterRowH *cluster_rows; int n_cluster_rows;
    LayerH *layers; int n_layers;
    CpPost *posts;
    FerroHandle avatars[AVATAR_COUNT];
    int64_t spark_fills[8], spark_pens[8];
    bool use_signals;
    int64_t slot_w, slot_sy;
    int32_t last_first_row;
} GauntletScreen;

static void make_cols_def(int count, double gap, char *out, size_t cap) {
    size_t pos = 0;
    for (int i = 0; i < count; i++) {
        if (i > 0) pos += (size_t)snprintf(out + pos, cap - pos, ",%.4g,", gap);
        if (pos + 2 < cap) out[pos++] = '*';
    }
    out[pos] = '\0';
}

static void bind_card(const Swatches *sw, CardH *cv, const CpPost *p, FerroHandle av, int32_t card, const int64_t fills[8], const int64_t pens[8]) {
    cv->card = card;
    check(ferro_set_handle(cv->avatar, G.p_source, av), "av");
    set_str(cv->title, G.p_text, p->title);
    set_str(cv->subtitle, G.p_text, p->subtitle);
    set_str(cv->body, G.p_text, p->body);
    cv->prog->card = card; cv->prog->fill_brush = sw->draw_palette[card % 8];
    cv->spark->card = card; cv->spark->fill_brush = fills[p->color % 8]; cv->spark->line_pen = pens[p->color % 8];
    check(ferro_set_handle(cv->chip_b[0], G.p_bg, sw->chip_bg[p->tag0_color]), "c0b");
    set_str(cv->chip_t[0], G.p_text, p->tag0);
    check(ferro_set_handle(cv->chip_t[0], G.p_fg, sw->gradient_end[p->tag0_color]), "c0f");
    check(ferro_set_handle(cv->chip_b[1], G.p_bg, sw->chip_bg[p->tag1_color]), "c1b");
    set_str(cv->chip_t[1], G.p_text, p->tag1);
    check(ferro_set_handle(cv->chip_t[1], G.p_fg, sw->gradient_end[p->tag1_color]), "c1f");
    check(ferro_set_handle(cv->chip_b[2], G.p_bg, sw->chip_bg[p->tag2_color]), "c2b");
    set_str(cv->chip_t[2], G.p_text, p->tag2);
    check(ferro_set_handle(cv->chip_t[2], G.p_fg, sw->gradient_end[p->tag2_color]), "c2f");
    set_str(cv->stat[0], G.p_text, p->stat0);
    set_str(cv->stat[1], G.p_text, p->stat1);
    set_str(cv->stat[2], G.p_text, p->stat2);
    bool vis = (card % 5) == 0;
    cv->badge_visible = vis;
    check(ferro_set_bool(cv->badge, G.p_visible, vis), "vis");
}

static void gauntlet_on_frame(GauntletScreen *g, const Swatches *sw, int32_t frame) {
    double raw_w = WIN_WIDTH * g->scale * cp_width_fraction(frame);
    double w = floor(raw_w + 0.5) / g->scale;
    double row_pitch = 180.0 * g->tier.scale;
    double scroll_y = (double)frame * GAUNTLET_SCROLL_PER_FRAME;
    int32_t first_row = (int32_t)(scroll_y / row_pitch);
    double sub_y = -(scroll_y - (double)first_row * row_pitch);

    if (g->use_signals) {
        sig_store_f64(g->slot_w, w);
        sig_store_f64(g->slot_sy, sub_y);
    } else {
        check(ferro_set_f64(g->content, G.p_width, w), "w");
        check(ferro_set_f64(g->list_shift, G.p_y, sub_y), "sy");
    }

    if (first_row != g->last_first_row) {
        g->last_first_row = first_row;
        for (int r = 0; r < g->n_card_rows; r++) {
            int first_card = (first_row + r) * g->tier.columns;
            for (int c = 0; c < g->card_rows[r].n_cards; c++) {
                int32_t card = first_card + c;
                bind_card(sw, &g->card_rows[r].cards[c], &g->posts[card % POST_COUNT],
                          g->avatars[card % AVATAR_COUNT], card, g->spark_fills, g->spark_pens);
            }
        }
        for (int ci = 0; ci < g->n_cluster_rows; ci++) {
            int cl = first_row / CARD_ROWS_PER_CLUSTER + ci;
            ClusterRowH *cr = &g->cluster_rows[ci];
            for (int k = 0; k < cr->n_chips; k++) {
                char buf[32];
                int n = snprintf(buf, sizeof buf, "C%d.L%d.%d", cl, cr->chips[k].remaining, cr->chips[k].chip_idx);
                set_str_n(cr->chips[k].text, G.p_text, buf, (size_t)n);
                int cidx = (cr->chips[k].remaining + cr->chips[k].chip_idx + cl) % 8;
                check(ferro_set_handle(cr->chips[k].border, G.p_bg, sw->palette[cidx]), "cbg");
            }
        }
    }

    char buf[32];
    for (int i = 0; i < g->n_tickers; i++) {
        TickerH *t = &g->tickers[i];
        int32_t cents = cp_ticker_cents(&t->q, frame);
        int np = cp_fmt_cents(cents, buf, sizeof buf);
        set_str_n(t->price, G.p_text, buf, (size_t)np);
        int nc = cp_fmt_change(t->q.base_cents, cents, buf, sizeof buf);
        set_str_n(t->change, G.p_text, buf, (size_t)nc);
        bool is_up = cents >= t->q.base_cents;
        if (is_up != t->was_up) {
            t->was_up = is_up;
            check(ferro_set_handle(t->change, G.p_fg, is_up ? sw->up : sw->down), "tfg");
        }
        t->bar->frame = frame;
        check(ferro_set_i64(t->bar_obj, g->cls.bar_frame_prop, frame), "bf");
    }

    for (int r = 0; r < g->n_card_rows; r++) {
        for (int c = 0; c < g->card_rows[r].n_cards; c++) {
            CardH *cv = &g->card_rows[r].cards[c];
            int pct = cp_progress_permille(cv->card, frame) / 10;
            int n = snprintf(buf, sizeof buf, "%d%%", pct);
            set_str_n(cv->percent, G.p_text, buf, (size_t)n);
            cv->prog->frame = frame;
            check(ferro_set_i64(cv->prog_obj, g->cls.bar_frame_prop, frame), "pf");
            cv->spark->frame = frame;
            check(ferro_set_i64(cv->spark_obj, g->cls.spark_frame_prop, frame), "sf");
            if (cv->badge_visible)
                check(ferro_set_f64(cv->badge_tilt, G.p_angle, cp_badge_degrees(cv->card, frame)), "ba");
        }
    }

    for (int i = 0; i < g->n_layers; i++) {
        LayerH *l = &g->layers[i];
        double deg = cp_layer_degrees(l->layer, frame);
        double lx = cp_layer_x(l->layer, frame);
        double ly = cp_layer_y(l->layer, frame);
        if (g->use_signals) {
            sig_store_f64(l->slot_tilt, deg);
            sig_store_f64(l->slot_x, lx);
            sig_store_f64(l->slot_y, ly);
            sig_store_f64(l->slot_nested, -deg);
        } else {
            check(ferro_set_f64(l->tilt, G.p_angle, deg), "la");
            check(ferro_set_f64(l->shift, G.p_x, lx), "lx");
            check(ferro_set_f64(l->shift, G.p_y, ly), "ly");
            check(ferro_set_f64(l->nested_tilt, G.p_angle, -deg), "lna");
        }
    }
    if (g->use_signals) ferro_signals_apply();
}

static GauntletScreen gauntlet_build(const Swatches *sw, CustomClasses cls, int tier_idx, double dpi, bool use_signals) {
    GauntletScreen g; memset(&g, 0, sizeof g);
    g.tier = cp_gauntlet_tier(tier_idx);
    g.scale = dpi; g.cls = cls; g.use_signals = use_signals; g.last_first_row = -1;
    double s = g.tier.scale;
    if (use_signals) SIG_TBL = ferro_signal_table(256);

    g.posts = cp_make_posts();
    uint8_t av_px[AVATAR_SIZE * AVATAR_SIZE * 4];
    for (int i = 0; i < AVATAR_COUNT; i++) {
        cp_avatar_rgba(i, av_px);
        g.avatars[i] = ferro_bitmap_from_pixels(AVATAR_SIZE, AVATAR_SIZE, FERRO_PIXEL_RGBA8888,
            FERRO_ALPHA_OPAQUE, AVATAR_SIZE * 4, av_px, (int64_t)sizeof av_px);
    }
    for (int i = 0; i < 8; i++) {
        int64_t rgb = PALETTE_ARGB[i] & 0x00FFFFFFLL;
        FerroGradientStop stops[2] = { { 0.0, rgb | (0x40LL << 24) }, { 1.0, rgb } };
        g.spark_fills[i] = ferro_draw_linear_gradient(0, 0, 0, 1, stops, 2, FERRO_SPREAD_PAD);
        g.spark_pens[i] = ferro_draw_pen(PALETTE_ARGB[i], 1.5 * s);
    }

    /* Row 0: Ticker WrapPanel */
    FerroHandle ticker_panel = ferro_create(G.t_wrap);
    check(ferro_set_f64(ticker_panel, G.p_item_sp, 4.0 * s), "is");
    check(ferro_set_f64(ticker_panel, G.p_line_sp, 4.0 * s), "ls");
    set_thickness(ticker_panel, G.p_margin, 8.0 * s, 8.0 * s, 8.0 * s, 8.0 * s);
    CpTicker *raw_t = cp_make_tickers(g.tier.tickers);
    g.n_tickers = g.tier.tickers;
    g.tickers = (TickerH *)calloc((size_t)g.n_tickers, sizeof(TickerH));
    for (int i = 0; i < g.n_tickers; i++) {
        TickerH *th = &g.tickers[i];
        th->q = raw_t[i]; th->was_up = true;
        FerroHandle sym = make_text(10.0 * s, sw->ink, true);
        set_str(sym, G.p_text, th->q.symbol); check(ferro_set_i64(sym, G.p_valign, 2), "va");
        th->price = make_text(10.0 * s, sw->body, false); check(ferro_set_i64(th->price, G.p_valign, 2), "va");
        th->change = make_text(10.0 * s, sw->up, false); check(ferro_set_i64(th->change, G.p_valign, 2), "va");
        th->bar_obj = ferro_create(cls.bar_cls);
        check(ferro_set_f64(th->bar_obj, G.p_width, 20.0 * s), "w");
        check(ferro_set_f64(th->bar_obj, G.p_height, 4.0 * s), "h");
        check(ferro_set_i64(th->bar_obj, G.p_valign, 2), "va");
        th->bar = (BarInst *)calloc(1, sizeof(BarInst));
        th->bar->kind = 0; th->bar->radius = 2.0 * s;
        th->bar->track_brush = sw->draw_hairline; th->bar->fill_brush = sw->draw_palette[i % 8];
        th->bar->base_cents = th->q.base_cents; th->bar->swing_cents = th->q.swing_cents;
        th->bar->step = th->q.step; th->bar->phase = th->q.phase;
        check(ferro_object_set_data(th->bar_obj, th->bar, NULL), "data");
        FerroHandle row = ferro_create(G.t_stack);
        check(ferro_set_i64(row, G.p_orient, ORIENT_HORIZONTAL), "o"); check(ferro_set_f64(row, G.p_spacing, 4.0 * s), "sp");
        check(ferro_add_child(row, sym), "add"); check(ferro_add_child(row, th->price), "add");
        check(ferro_add_child(row, th->change), "add"); check(ferro_add_child(row, th->bar_obj), "add");
        FerroHandle b = ferro_create(G.t_border);
        check(ferro_set_handle(b, G.p_bg, sw->white), "bg"); set_corner(b, 6.0 * s);
        set_thickness(b, G.p_padding, 6.0 * s, 3.0 * s, 6.0 * s, 3.0 * s);
        check(ferro_add_child(b, row), "add");
        check(ferro_add_child(ticker_panel, b), "add");
        ferro_release(sym); ferro_release(row); ferro_release(b);
    }
    free(raw_t);

    /* Row 1: Viewport with 100% fill sets */
    int sets = s <= 0.16 ? 3 : (s <= 0.45 ? 2 : 1);
    FerroHandle list_stack = ferro_create(G.t_stack);
    g.list_shift = ferro_create(G.t_translate);
    check(ferro_set_handle(list_stack, G.p_rtransform, g.list_shift), "rt");
    g.n_card_rows = sets * 5;
    g.card_rows = (CardRowH *)calloc((size_t)g.n_card_rows, sizeof(CardRowH));
    g.n_cluster_rows = sets;
    g.cluster_rows = (ClusterRowH *)calloc((size_t)g.n_cluster_rows, sizeof(ClusterRowH));
    char cols_def[512]; make_cols_def(g.tier.columns, 8.0 * s, cols_def, sizeof cols_def);
    char cl_cols[64]; make_cols_def(3, 2.0 * s, cl_cols, sizeof cl_cols);
    char shadow[64]; snprintf(shadow, sizeof shadow, "0 %.4g %.4g 0 #3D000000", s, 3.0 * s);
    static const char *const FLBL[3] = { "likes", "replies", "shares" };

    int cr_idx = 0;
    for (int st = 0; st < sets; st++) {
        for (int r = 0; r < 5; r++) {
            CardRowH *cr = &g.card_rows[cr_idx++];
            cr->root = ferro_create(G.t_grid);
            set_thickness(cr->root, G.p_margin, 8.0 * s, 0.0, 8.0 * s, 8.0 * s);
            set_str(cr->root, G.p_col_defs, cols_def);
            cr->n_cards = g.tier.columns;
            cr->cards = (CardH *)calloc((size_t)cr->n_cards, sizeof(CardH));
            for (int c = 0; c < cr->n_cards; c++) {
                CardH *cv = &cr->cards[c]; cv->badge_visible = true;
                cv->avatar = ferro_create(G.t_image);
                check(ferro_set_f64(cv->avatar, G.p_width, 32.0 * s), "w");
                check(ferro_set_f64(cv->avatar, G.p_height, 32.0 * s), "h");
                check(ferro_set_i64(cv->avatar, G.p_stretch, 3), "st"); /* UniformToFill */
                FerroHandle avc = ferro_create(G.t_border); set_corner(avc, 16.0 * s);
                check(ferro_set_bool(avc, G.p_clip, true), "cl"); check(ferro_set_i64(avc, G.p_valign, 2), "va");
                set_thickness(avc, G.p_margin, 0, 0, 8.0 * s, 0); check(ferro_add_child(avc, cv->avatar), "add");
                cv->title = make_paragraph(13.0 * s, sw->ink, 2, true);
                cv->subtitle = make_text(11.0 * s, sw->muted, false);
                check(ferro_set_i64(cv->subtitle, G.p_max_lines, 1), "ml");
                set_str(cv->subtitle, G.p_trimming, "CharacterEllipsis");
                FerroHandle ht = ferro_create(G.t_stack); check(ferro_set_i64(ht, G.p_valign, 2), "va");
                check(ferro_add_child(ht, cv->title), "add"); check(ferro_add_child(ht, cv->subtitle), "add");
                check(ferro_set_i64(ht, G.p_grid_col, 1), "gc");
                FerroHandle hdr = ferro_create(G.t_grid); set_str(hdr, G.p_col_defs, "Auto,*");
                check(ferro_add_child(hdr, avc), "add"); check(ferro_add_child(hdr, ht), "add");
                ferro_release(avc); ferro_release(ht);
                cv->body = make_paragraph(12.0 * s, sw->body, 4, false);
                cv->prog_obj = ferro_create(cls.bar_cls);
                check(ferro_set_f64(cv->prog_obj, G.p_height, 6.0 * s), "h");
                check(ferro_set_i64(cv->prog_obj, G.p_valign, 2), "va");
                cv->prog = (BarInst *)calloc(1, sizeof(BarInst));
                cv->prog->kind = 1; cv->prog->radius = 3.0 * s;
                cv->prog->track_brush = sw->draw_hairline; cv->prog->fill_brush = sw->draw_palette[0];
                check(ferro_object_set_data(cv->prog_obj, cv->prog, NULL), "d");
                cv->percent = make_text(10.0 * s, sw->muted, false);
                check(ferro_set_i64(cv->percent, G.p_valign, 2), "va");
                set_thickness(cv->percent, G.p_margin, 6.0 * s, 0, 0, 0);
                check(ferro_set_i64(cv->percent, G.p_grid_col, 1), "gc");
                FerroHandle prow = ferro_create(G.t_grid); set_str(prow, G.p_col_defs, "*,Auto");
                check(ferro_add_child(prow, cv->prog_obj), "add"); check(ferro_add_child(prow, cv->percent), "add");
                cv->spark_obj = ferro_create(cls.spark_cls);
                check(ferro_set_f64(cv->spark_obj, G.p_height, 36.0 * s), "h");
                cv->spark = (SparkInst *)calloc(1, sizeof(SparkInst));
                cv->spark->fill_brush = g.spark_fills[0]; cv->spark->line_pen = g.spark_pens[0];
                check(ferro_object_set_data(cv->spark_obj, cv->spark, NULL), "d");
                FerroHandle cflow = ferro_create(G.t_wrap);
                check(ferro_set_f64(cflow, G.p_item_sp, 4.0 * s), "is");
                check(ferro_set_f64(cflow, G.p_line_sp, 4.0 * s), "ls");
                for (int k = 0; k < 3; k++) {
                    cv->chip_t[k] = make_text(10.0 * s, sw->ink, false);
                    cv->chip_b[k] = ferro_create(G.t_border); set_corner(cv->chip_b[k], 10.0 * s);
                    set_thickness(cv->chip_b[k], G.p_padding, 8.0 * s, 3.0 * s, 8.0 * s, 3.0 * s);
                    check(ferro_add_child(cv->chip_b[k], cv->chip_t[k]), "add");
                    check(ferro_add_child(cflow, cv->chip_b[k]), "add");
                }
                FerroHandle footer = ferro_create(G.t_grid); set_str(footer, G.p_col_defs, "*,1,*,1,*");
                for (int k = 0; k < 3; k++) {
                    if (k > 0) {
                        FerroHandle div = ferro_create(G.t_border);
                        check(ferro_set_handle(div, G.p_bg, sw->hairline), "bg");
                        check(ferro_set_i64(div, G.p_grid_col, k * 2 - 1), "gc");
                        check(ferro_add_child(footer, div), "add"); ferro_release(div);
                    }
                    cv->stat[k] = make_text(12.0 * s, sw->ink, true);
                    check(ferro_set_i64(cv->stat[k], G.p_halign, 2), "ha");
                    FerroHandle fl = make_text(9.0 * s, sw->muted, false); set_str(fl, G.p_text, FLBL[k]);
                    check(ferro_set_i64(fl, G.p_halign, 2), "ha");
                    FerroHandle ctr = ferro_create(G.t_stack);
                    check(ferro_add_child(ctr, cv->stat[k]), "add"); check(ferro_add_child(ctr, fl), "add");
                    check(ferro_set_i64(ctr, G.p_grid_col, k * 2), "gc");
                    check(ferro_add_child(footer, ctr), "add");
                    ferro_release(fl); ferro_release(ctr);
                }
                FerroHandle col = ferro_create(G.t_stack); check(ferro_set_f64(col, G.p_spacing, 6.0 * s), "sp");
                check(ferro_add_child(col, hdr), "add"); check(ferro_add_child(col, cv->body), "add");
                check(ferro_add_child(col, prow), "add"); check(ferro_add_child(col, cv->spark_obj), "add");
                check(ferro_add_child(col, cflow), "add"); check(ferro_add_child(col, footer), "add");
                ferro_release(hdr); ferro_release(prow); ferro_release(cflow); ferro_release(footer);
                FerroHandle fbox = ferro_create(G.t_border);
                check(ferro_set_handle(fbox, G.p_bg, sw->white), "bg");
                check(ferro_set_handle(fbox, G.p_border_brush, sw->hairline), "bb");
                set_thickness(fbox, G.p_border_thick, 1.0, 1.0, 1.0, 1.0); set_corner(fbox, 12.0 * s);
                double pi = 10.0 * s - 1.0 > 0.0 ? 10.0 * s - 1.0 : 0.0;
                set_thickness(fbox, G.p_padding, pi, pi, pi, pi);
                set_str(fbox, G.p_box_shadow, shadow);
                check(ferro_add_child(fbox, col), "add"); ferro_release(col);
                FerroHandle hot = make_text(9.0 * s, sw->white, true); set_str(hot, G.p_text, "HOT");
                cv->badge = ferro_create(G.t_border); check(ferro_set_handle(cv->badge, G.p_bg, sw->palette[0]), "bg");
                set_corner(cv->badge, 8.0 * s); set_thickness(cv->badge, G.p_padding, 6.0 * s, 2.0 * s, 6.0 * s, 2.0 * s);
                check(ferro_set_i64(cv->badge, G.p_halign, 3), "ha"); check(ferro_set_i64(cv->badge, G.p_valign, 1), "va");
                set_thickness(cv->badge, G.p_margin, 6.0 * s, 6.0 * s, 6.0 * s, 6.0 * s);
                check(ferro_set_f64(cv->badge, G.p_opacity, 0.9), "op");
                cv->badge_tilt = ferro_create(G.t_rotate);
                check(ferro_set_handle(cv->badge, G.p_rtransform, cv->badge_tilt), "rt");
                check(ferro_add_child(cv->badge, hot), "add"); ferro_release(hot);
                FerroHandle cp = ferro_create(G.t_panel); check(ferro_set_i64(cp, G.p_valign, 1), "va");
                check(ferro_add_child(cp, fbox), "add"); check(ferro_add_child(cp, cv->badge), "add");
                ferro_release(fbox);
                check(ferro_set_i64(cp, G.p_grid_col, c * 2), "gc");
                check(ferro_add_child(cr->root, cp), "add"); ferro_release(cp);
            }
            check(ferro_add_child(list_stack, cr->root), "add");
        }
        /* Cluster row */
        ClusterRowH *cl = &g.cluster_rows[st];
        cl->n_chips = (g.tier.depth + 1) * 3;
        cl->chips = (ClusterChipH *)calloc((size_t)cl->n_chips, sizeof(ClusterChipH));
        int ci = 0; FerroHandle inner = 0;
        for (int rem = 0; rem <= g.tier.depth; rem++) {
            FerroHandle row = ferro_create(G.t_grid); set_str(row, G.p_col_defs, cl_cols);
            for (int c = 0; c < 3; c++) {
                FerroHandle txt = make_text(9.0 * s, sw->white, false); check(ferro_set_i64(txt, G.p_wrapping, WRAP_WRAP), "w");
                FerroHandle b = ferro_create(G.t_border); set_corner(b, 2.0 * s);
                check(ferro_set_i64(b, G.p_valign, 1), "va"); check(ferro_set_i64(b, G.p_grid_col, c * 2), "gc");
                check(ferro_add_child(b, txt), "add"); check(ferro_add_child(row, b), "add");
                cl->chips[ci++] = (ClusterChipH){ b, txt, rem, c };
            }
            FerroHandle stack = ferro_create(G.t_stack); check(ferro_set_f64(stack, G.p_spacing, s), "sp");
            check(ferro_add_child(stack, row), "add"); ferro_release(row);
            if (inner) { check(ferro_add_child(stack, inner), "add"); ferro_release(inner); }
            FerroHandle view = ferro_create(G.t_border);
            check(ferro_set_handle(view, G.p_bg, sw->level_bg[rem % 2]), "bg"); set_corner(view, 4.0 * s);
            set_thickness(view, G.p_padding, 3.0 * s, s, s, s);
            check(ferro_add_child(view, stack), "add"); ferro_release(stack);
            inner = view;
        }
        set_thickness(inner, G.p_margin, 8.0 * s, 0.0, 8.0 * s, 8.0 * s);
        cl->root = inner;
        check(ferro_add_child(list_stack, cl->root), "add");
    }

    FerroHandle viewport = ferro_create(G.t_border);
    check(ferro_set_bool(viewport, G.p_clip, true), "clip");
    check(ferro_add_child(viewport, list_stack), "add");
    ferro_release(list_stack);

    /* content > area > [viewport, StackedLayers*] matching Rust GauntletView 1:1 */
    FerroHandle area = ferro_create(G.t_grid);
    check(ferro_set_bool(area, G.p_clip, true), "clip");
    check(ferro_set_i64(area, G.p_grid_row, 1), "gr");
    check(ferro_add_child(area, viewport), "add");
    ferro_release(viewport);

    g.n_layers = g.tier.layers;
    g.layers = (LayerH *)calloc((size_t)g.n_layers, sizeof(LayerH));
    for (int l = 0; l < g.n_layers; l++) {
        LayerH *lh = &g.layers[l]; lh->layer = l;
        char lbuf[48];
        FerroHandle title = make_text(13.0, sw->white, true);
        snprintf(lbuf, sizeof lbuf, "Stacked layer %d", l + 1); set_str(title, G.p_text, lbuf);
        FerroHandle cells = ferro_create(G.t_stack); check(ferro_set_f64(cells, G.p_spacing, 3.0), "sp");
        for (int r = 0; r < g.tier.layer_rows; r++) {
            FerroHandle line = ferro_create(G.t_stack);
            check(ferro_set_i64(line, G.p_orient, ORIENT_HORIZONTAL), "o"); check(ferro_set_f64(line, G.p_spacing, 3.0), "sp");
            for (int c = 0; c < LAYER_COLUMNS; c++) {
                int cell = r * LAYER_COLUMNS + c;
                FerroHandle lbl = make_text(9.0, sw->white, false);
                snprintf(lbuf, sizeof lbuf, "%d", cell + 1); set_str(lbl, G.p_text, lbuf);
                check(ferro_set_i64(lbl, G.p_halign, 2), "ha"); check(ferro_set_i64(lbl, G.p_valign, 2), "va");
                FerroHandle bc = ferro_create(G.t_border);
                check(ferro_set_handle(bc, G.p_bg, sw->palette[cp_layer_cell_color(l, cell)]), "bg");
                set_corner(bc, 4.0); check(ferro_set_f64(bc, G.p_width, 22.0), "w"); check(ferro_set_f64(bc, G.p_height, 22.0), "h");
                check(ferro_add_child(bc, lbl), "add"); check(ferro_add_child(line, bc), "add");
                ferro_release(lbl); ferro_release(bc);
            }
            check(ferro_add_child(cells, line), "add"); ferro_release(line);
        }
        FerroHandle hd = make_text(11.0, sw->ink, true);
        snprintf(lbuf, sizeof lbuf, "Nested in layer %d", l + 1); set_str(hd, G.p_text, lbuf);
        FerroHandle nb = make_text(11.0, sw->body, false); set_str(nb, G.p_text, "Tilts against its panel");
        FerroHandle nl = ferro_create(G.t_stack); check(ferro_set_f64(nl, G.p_spacing, 2.0), "sp");
        check(ferro_add_child(nl, hd), "add"); check(ferro_add_child(nl, nb), "add");
        FerroHandle nested = ferro_create(G.t_border);
        check(ferro_set_handle(nested, G.p_bg, sw->nested_bg), "bg"); set_corner(nested, 8.0);
        set_thickness(nested, G.p_padding, 8, 8, 8, 8);
        lh->nested_tilt = ferro_create(G.t_rotate);
        check(ferro_set_handle(nested, G.p_rtransform, lh->nested_tilt), "rt");
        check(ferro_add_child(nested, nl), "add");
        ferro_release(hd); ferro_release(nb); ferro_release(nl);
        FerroHandle col = ferro_create(G.t_stack); check(ferro_set_f64(col, G.p_spacing, 8.0), "sp");
        check(ferro_add_child(col, title), "add"); check(ferro_add_child(col, cells), "add"); check(ferro_add_child(col, nested), "add");
        ferro_release(title); ferro_release(cells); ferro_release(nested);
        lh->tilt = ferro_create(G.t_rotate);
        FerroHandle inner = ferro_create(G.t_border);
        check(ferro_set_f64(inner, G.p_width, 220.0), "w"); check(ferro_set_handle(inner, G.p_bg, sw->layer_bg), "bg");
        set_corner(inner, 12.0); set_thickness(inner, G.p_padding, 10, 10, 10, 10);
        check(ferro_set_handle(inner, G.p_rtransform, lh->tilt), "rt"); check(ferro_add_child(inner, col), "add");
        ferro_release(col);
        lh->shift = ferro_create(G.t_translate);
        FerroHandle outer = ferro_create(G.t_border);
        check(ferro_set_i64(outer, G.p_halign, 1), "ha"); check(ferro_set_i64(outer, G.p_valign, 1), "va");
        check(ferro_set_handle(outer, G.p_rtransform, lh->shift), "rt"); check(ferro_add_child(outer, inner), "add");
        ferro_release(inner);
        check(ferro_add_child(area, outer), "add"); ferro_release(outer);
        if (use_signals) {
            lh->slot_tilt = ferro_signal_new(FERRO_SIGNAL_F64);
            lh->slot_x = ferro_signal_new(FERRO_SIGNAL_F64);
            lh->slot_y = ferro_signal_new(FERRO_SIGNAL_F64);
            lh->slot_nested = ferro_signal_new(FERRO_SIGNAL_F64);
            ferro_signal_bind(lh->slot_tilt, lh->tilt, G.p_angle);
            ferro_signal_bind(lh->slot_x, lh->shift, G.p_x);
            ferro_signal_bind(lh->slot_y, lh->shift, G.p_y);
            ferro_signal_bind(lh->slot_nested, lh->nested_tilt, G.p_angle);
        }
    }

    g.content = ferro_create(G.t_grid);
    set_str(g.content, G.p_row_defs, "Auto,*");
    check(ferro_set_i64(g.content, G.p_halign, 1), "ha");
    check(ferro_set_i64(g.content, G.p_grid_row, 1), "gr");
    check(ferro_add_child(g.content, ticker_panel), "add");
    check(ferro_add_child(g.content, area), "add");
    ferro_release(ticker_panel); ferro_release(area);

    g.root = ferro_create(G.t_grid);
    check(ferro_set_handle(g.root, G.p_bg, sw->surface), "bg");
    set_str(g.root, G.p_row_defs, "56,*");
    FerroHandle top = make_top_bar(sw, "Gauntlet");
    check(ferro_add_child(g.root, top), "add");
    check(ferro_add_child(g.root, g.content), "add");
    ferro_release(top);

    if (use_signals) {
        g.slot_w = ferro_signal_new(FERRO_SIGNAL_F64);
        g.slot_sy = ferro_signal_new(FERRO_SIGNAL_F64);
        ferro_signal_bind(g.slot_w, g.content, G.p_width);
        ferro_signal_bind(g.slot_sy, g.list_shift, G.p_y);
    }
    gauntlet_on_frame(&g, sw, 0);
    return g;
}

/* ==================== SCREEN 3: PATCHWORK + CHAT ==================== */
typedef struct {
    int id;
    FerroHandle root, header, title, shift;
    TileHandles *tiles; int n_tiles;
    bool attached;
} PatchCardH;

typedef struct {
    FerroHandle root, text_obj, gif_obj;
    int kind, last_turn, table_shown;
    size_t last_chars;
    FerroHandle table_rows[6];
} ChatSlotH;

typedef struct {
    FerroHandle root, clock;
    CpPatchTiles pt;
    double pw, ph;
    FerroHandle *recolor_tiles; CpInTurn recolor_turn;
    CpCardsSpec cards_spec; FerroHandle cards_patch;
    PatchCardH *card_pool; int *card_placed; int card_places, card_moves;
    FerroHandle reorder_wrap; int reorder_count, reorder_swapped;
    FerroHandle *deep_numbers; CpInTurn deep_turn;
    FerroHandle scroll_stack; FerroHandle *scroll_rows; FrameEnc scroll_enc;
    int scroll_total, scroll_visible, scroll_last_first;
    FerroHandle para_text; char *para_buf; size_t para_len; int para_words, para_changed;
    FerroHandle *pile_tiles; int pile_count, pile_opaque;
    FerroHandle chat_status_tb, chat_spinner_tilt, chat_list_stack, chat_scroller;
    ChatSlotH chat_slots[CHAT_TURN_LEN];
    FerroHandle chat_gif_bmps[8];
    int chat_token_count, chat_last_block;
    bool use_signals;
    int64_t slot_clock, slot_spin;
} PatchworkScreen;

static FerroHandle make_patch_box(double pw, double ph) {
    FerroHandle c = ferro_create(G.t_canvas);
    check(ferro_set_f64(c, G.p_width, pw), "w"); check(ferro_set_f64(c, G.p_height, ph), "h");
    check(ferro_set_bool(c, G.p_clip, true), "clip");
    return c;
}

static FerroHandle make_scroll_row_batched(FrameEnc *enc, CpPatchTiles pt, int row) {
    enc->len = 0;
    double pad = pt.height * 0.06, dot = pt.height * 0.22;
    char pad_s[32], cor_s[32], mar_s[48], dr_s[32];
    snprintf(pad_s, sizeof pad_s, "%.4g", pad);
    snprintf(cor_s, sizeof cor_s, "%.4g", WALL_CORNER);
    snprintf(mar_s, sizeof mar_s, "%.4g,0,0,%.4g", PW_GAP, PW_GAP);
    snprintf(dr_s, sizeof dr_s, "%.4g", dot * 0.5);

    fe_open(enc, G.t_stack, 0);
    fe_i64(enc, G.p_orient, ORIENT_HORIZONTAL); fe_f64(enc, G.p_spacing, PW_GAP); fe_text(enc, G.p_margin, mar_s);
    for (int c = 0; c < pt.columns; c++) {
        int idx = row * pt.columns + c;
        char lb[8], vb[8]; cp_wall_label(idx, lb); cp_wall_value(idx, vb);
        fe_open(enc, G.t_border, 0);
        fe_f64(enc, G.p_width, pt.width); fe_f64(enc, G.p_height, pt.height);
        fe_text(enc, G.p_corner, cor_s); fe_text(enc, G.p_padding, pad_s);
        fe_bool(enc, G.p_clip, true); fe_text(enc, G.p_bg, PALETTE_HEX[idx % 8]);
        fe_open(enc, G.t_stack, 0);
        fe_open(enc, G.t_text, 0);
        fe_f64(enc, G.p_font_size, pt.height * 0.30); fe_text(enc, G.p_fg, "#FFFFFFFF");
        fe_text(enc, G.p_font_weight, "Bold"); fe_text(enc, G.p_text, lb);
        fe_close(enc);
        fe_open(enc, G.t_stack, 0);
        fe_i64(enc, G.p_orient, ORIENT_HORIZONTAL); fe_f64(enc, G.p_spacing, dot * 0.5);
        fe_open(enc, G.t_border, 0);
        fe_f64(enc, G.p_width, dot); fe_f64(enc, G.p_height, dot);
        fe_text(enc, G.p_corner, dr_s); fe_i64(enc, G.p_valign, 2);
        fe_text(enc, G.p_bg, CHIP_BG_HEX[(idx / 8) % 8]);
        fe_close(enc);
        fe_open(enc, G.t_text, 0);
        fe_f64(enc, G.p_font_size, pt.height * 0.26); fe_text(enc, G.p_fg, "#FFFFFFFF");
        fe_text(enc, G.p_text, vb);
        fe_close(enc);
        fe_close(enc); fe_close(enc); fe_close(enc);
    }
    fe_close(enc);
    FerroHandle host = ferro_create(G.t_border);
    check(ferro_frame_commit_bytes(host, enc->buf, (int64_t)enc->len), "scroll_commit");
    return host;
}

static void bind_chat_slot(ChatSlotH *slot, int block_idx, int shown) {
    if (slot->kind == CHAT_KIND_HEADING || slot->kind == CHAT_KIND_PARAGRAPH || slot->kind == CHAT_KIND_CODE) {
        const char *full = cp_chat_block_text(block_idx % CHAT_TURN_LEN);
        size_t flen = strlen(full);
        size_t now = (size_t)shown >= flen ? flen : ((size_t)shown * CHAT_TOKEN_CHARS > flen ? flen : (size_t)shown * CHAT_TOKEN_CHARS);
        int turn = block_idx / CHAT_TURN_LEN;
        if (slot->last_turn == turn && slot->last_chars == now) return;
        slot->last_turn = turn; slot->last_chars = now;
        char buf[1024];
        int p = slot->kind == CHAT_KIND_CODE
            ? snprintf(buf, sizeof buf, "// #%05d\n", turn % 100000)
            : snprintf(buf, sizeof buf, "#%05d ", turn % 100000);
        if ((size_t)p + now >= sizeof buf) now = sizeof buf - 1 - (size_t)p;
        memcpy(buf + p, full, now);
        set_str_n(slot->text_obj, G.p_text, buf, (size_t)p + now);
    } else if (slot->kind == CHAT_KIND_TABLE) {
        int count = shown < 0 ? 0 : (shown > 6 ? 6 : shown);
        while (slot->table_shown > count) ferro_remove_child(slot->root, slot->table_rows[--slot->table_shown]);
        while (slot->table_shown < count) check(ferro_add_child(slot->root, slot->table_rows[slot->table_shown++]), "tadd");
    }
}

static void patchwork_on_frame(PatchworkScreen *s, const Swatches *sw, int32_t frame) {
    char buf[64];
    int n = snprintf(buf, sizeof buf, "frame %06d", frame);
    double spin = (double)frame * CHAT_SPIN_DEGREES;
    if (s->use_signals) {
        check(ferro_signal_set_str(s->slot_clock, buf, (int64_t)n), "sclk");
        sig_store_f64(s->slot_spin, spin);
    } else {
        set_str_n(s->clock, G.p_text, buf, (size_t)n);
        check(ferro_set_f64(s->chat_spinner_tilt, G.p_angle, spin), "spin");
    }

    /* 2. Recolor */
    int rf = cp_inturn_changed_row(s->recolor_turn, frame) * s->pt.columns;
    for (int idx = rf; idx < rf + s->pt.columns; idx++) {
        int c = (idx + cp_inturn_step(s->recolor_turn, idx, frame)) % 8;
        check(ferro_set_handle(s->recolor_tiles[idx], G.p_bg, sw->palette[c]), "rbg");
    }

    /* 3. Cards */
    int moves = frame / PW_CARD_FRAMES;
    if (moves != s->card_moves) {
        s->card_moves = moves;
        int begun = moves * PW_CARD_FRAMES;
        int wanted[64];
        for (int p = 0; p < s->card_places; p++) {
            int wid = -1; double top = 0;
            wanted[p] = cp_cards_place(s->cards_spec, p, begun, &wid, &top) ? wid : -1;
        }
        for (int pi = 0; pi < s->card_places; pi++) {
            if (!s->card_pool[pi].attached) continue;
            bool keep = false;
            for (int p = 0; p < s->card_places; p++) if (wanted[p] == s->card_pool[pi].id) keep = true;
            if (!keep) {
                ferro_remove_child(s->cards_patch, s->card_pool[pi].root);
                s->card_pool[pi].attached = false; s->card_pool[pi].id = -1;
            }
        }
        int total_t = s->cards_spec.columns * s->cards_spec.rows;
        for (int p = 0; p < s->card_places; p++) {
            int wid = wanted[p];
            if (wid < 0) { s->card_placed[p] = -1; continue; }
            int found = -1;
            for (int pi = 0; pi < s->card_places; pi++)
                if (s->card_pool[pi].attached && s->card_pool[pi].id == wid) { found = pi; break; }
            if (found < 0) {
                for (int pi = 0; pi < s->card_places; pi++)
                    if (!s->card_pool[pi].attached) { found = pi; break; }
                if (found >= 0) {
                    PatchCardH *pc = &s->card_pool[found];
                    pc->id = wid;
                    check(ferro_set_handle(pc->header, G.p_bg, sw->gradient_end[wid % 8]), "hbg");
                    int tn = snprintf(buf, sizeof buf, "Group %05d", wid % 100000);
                    set_str_n(pc->title, G.p_text, buf, (size_t)tn);
                    for (int i = 0; i < pc->n_tiles; i++) {
                        int tidx = (int)(((int64_t)wid * total_t + i) % 100000LL);
                        bind_tile(sw, pc->tiles[i], tidx, sw->palette[tidx % 8]);
                    }
                    check(ferro_add_child(s->cards_patch, pc->root), "add");
                    pc->attached = true;
                }
            }
            if (found >= 0) check(ferro_set_i64(s->card_pool[found].root, G.p_zindex, p), "z");
            s->card_placed[p] = found;
        }
    }
    for (int p = 0; p < s->card_places; p++) {
        int pi = s->card_placed[p];
        if (pi >= 0) {
            int wid; double top;
            if (!cp_cards_place(s->cards_spec, p, frame, &wid, &top)) top = -s->cards_spec.height;
            check(ferro_set_f64(s->card_pool[pi].shift, G.p_y, top), "cy");
        }
    }

    /* 4. Reorder (O(1) ferro_panel_move_child) */
    if (s->reorder_count >= 2) {
        int swap = cp_reorder_swap(frame, s->reorder_count);
        int prev = s->reorder_swapped;
        if (swap != prev) {
            if (prev >= 0) check(ferro_panel_move_child(s->reorder_wrap, prev, prev + 1), "mv1");
            check(ferro_panel_move_child(s->reorder_wrap, swap, swap + 1), "mv2");
            s->reorder_swapped = swap;
        }
    }

    /* 5. Deep */
    int df = cp_inturn_changed_row(s->deep_turn, frame) * s->deep_turn.columns;
    for (int idx = df; idx < df + s->deep_turn.columns; idx++) {
        int num = (idx * 7 + cp_inturn_step(s->deep_turn, idx, frame)) % 1000;
        int dn = snprintf(buf, sizeof buf, "%03d", num);
        set_str_n(s->deep_numbers[idx], G.p_text, buf, (size_t)dn);
    }

    /* 6. Scroll (batched FrameEncoder commit) */
    int first = cp_scroll_first(frame, s->scroll_total, s->scroll_visible);
    if (first != s->scroll_last_first) {
        if (first == s->scroll_last_first + 1 && s->scroll_visible > 0) {
            FerroHandle old = s->scroll_rows[0];
            ferro_frame_clear(old); ferro_remove_child(s->scroll_stack, old); ferro_release(old);
            memmove(s->scroll_rows, s->scroll_rows + 1, (size_t)(s->scroll_visible - 1) * sizeof(FerroHandle));
            FerroHandle nr = make_scroll_row_batched(&s->scroll_enc, s->pt, first + s->scroll_visible - 1);
            check(ferro_add_child(s->scroll_stack, nr), "sadd");
            s->scroll_rows[s->scroll_visible - 1] = nr;
        } else {
            for (int r = 0; r < s->scroll_visible; r++) {
                ferro_frame_clear(s->scroll_rows[r]); ferro_remove_child(s->scroll_stack, s->scroll_rows[r]); ferro_release(s->scroll_rows[r]);
            }
            for (int r = 0; r < s->scroll_visible; r++) {
                s->scroll_rows[r] = make_scroll_row_batched(&s->scroll_enc, s->pt, first + r);
                check(ferro_add_child(s->scroll_stack, s->scroll_rows[r]), "sadd");
            }
        }
        s->scroll_last_first = first;
    }

    /* 7. Paragraph */
    cp_para_patch(s->para_buf, s->para_changed, s->para_changed);
    s->para_changed = cp_para_changed(frame, s->para_words);
    cp_para_patch(s->para_buf, s->para_changed, frame % 100000);
    set_str_n(s->para_text, G.p_text, s->para_buf, s->para_len);

    /* 8. Pile */
    check(ferro_set_handle(s->pile_tiles[s->pile_opaque], G.p_bg, sw->pile_trans[s->pile_opaque % 8]), "p0");
    s->pile_opaque = (int)(((int64_t)frame * PW_JUMP) % s->pile_count);
    check(ferro_set_handle(s->pile_tiles[s->pile_opaque], G.p_bg, sw->pile_opaque), "p1");

    /* 9. Chat */
    int gidx = (frame / CHAT_GIF_HOLD) % 8;
    check(ferro_set_handle(s->chat_slots[11].gif_obj, G.p_source, s->chat_gif_bmps[gidx]), "gif");
    s->chat_token_count += CHAT_TOKENS_PER_FRAME;
    CpChatToken arr = cp_chat_token_after(s->chat_token_count);
    int sn = snprintf(buf, sizeof buf, "%s... (%06d tokens)", cp_chat_doing(arr.block % CHAT_TURN_LEN), arr.count % 1000000);
    set_str_n(s->chat_status_tb, G.p_text, buf, (size_t)sn);
    int before = s->chat_last_block;
    s->chat_last_block = arr.block;
    if (before >= 0 && before != arr.block) bind_chat_slot(&s->chat_slots[before % CHAT_TURN_LEN], before, 999999);
    if (arr.block < CHAT_TURN_LEN && arr.block > before) {
        for (int b = before + 1; b <= arr.block && b < CHAT_TURN_LEN; b++)
            check(ferro_add_child(s->chat_list_stack, s->chat_slots[b].root), "cadd");
    }
    bind_chat_slot(&s->chat_slots[arr.block % CHAT_TURN_LEN], arr.block, arr.shown);
    set_str(s->chat_scroller, G.p_offset, "0,100000");

    if (s->use_signals) ferro_signals_apply();
}

static PatchworkScreen patchwork_build(const Swatches *sw, CustomClasses cls, int tier, bool use_signals) {
    PatchworkScreen s; memset(&s, 0, sizeof s);
    s.use_signals = use_signals; s.card_moves = -1; s.reorder_swapped = -1; s.chat_last_block = -1;
    if (use_signals) SIG_TBL = ferro_signal_table(64);
    double tw, th; cp_wall_tier(tier, &tw, &th);
    double area_h = WIN_HEIGHT - 56.0 - WALL_CLOCK_HEIGHT;
    s.pw = floor((WIN_WIDTH - CHAT_WIDTH) / PW_PATCH_COLUMNS);
    s.ph = floor(area_h / PW_PATCH_ROWS);
    s.pt = cp_pw_tiles(tw, th, s.pw, s.ph);
    double pad = s.pt.height * 0.06;
    int pt_count = s.pt.columns * s.pt.rows;

    s.clock = make_text(WALL_CLOCK_TEXT, sw->white, false);
    set_thickness(s.clock, G.p_margin, 8, 0, 8, 0);
    check(ferro_set_i64(s.clock, G.p_valign, 2), "va"); check(ferro_set_i64(s.clock, G.p_grid_row, 1), "gr");
    FerroHandle patches = ferro_create(G.t_canvas);

    /* 0. Still */
    FerroHandle p0 = make_patch_box(s.pw, s.ph);
    for (int i = 0; i < pt_count; i++) {
        TileHandles t = make_tile(sw, s.pt.width, s.pt.height, s.pt.height, pad, sw->palette[i % 8], i, false);
        check(ferro_set_f64(t.border, G.p_cleft, PW_GAP + (double)(i % s.pt.columns) * (s.pt.width + PW_GAP)), "cl");
        check(ferro_set_f64(t.border, G.p_ctop, PW_GAP + (double)(i / s.pt.columns) * (s.pt.height + PW_GAP)), "ct");
        check(ferro_add_child(p0, t.border), "add"); ferro_release(t.border);
    }
    check(ferro_set_f64(p0, G.p_cleft, 0), "cl"); check(ferro_set_f64(p0, G.p_ctop, 0), "ct");
    check(ferro_add_child(patches, p0), "add"); ferro_release(p0);

    /* 1. Charts */
    FerroHandle p1 = make_patch_box(s.pw, s.ph);
    int chc = s.pt.columns / 2 < 1 ? 1 : s.pt.columns / 2;
    int chr = s.pt.rows / 2 < 1 ? 1 : s.pt.rows / 2;
    double chw = 2.0 * s.pt.width + PW_GAP, chh = 2.0 * s.pt.height + PW_GAP;
    double step = chw / (double)(PW_CHART_POINTS - 1);
    ChartsInst *ci = (ChartsInst *)calloc(1, sizeof(ChartsInst));
    ci->count = chc * chr;
    ci->geoms = (FerroHandle *)calloc((size_t)ci->count, sizeof(FerroHandle));
    ci->pens = (int64_t *)calloc((size_t)ci->count, sizeof(int64_t));
    for (int i = 0; i < ci->count; i++) {
        double ox = PW_GAP + (double)(i % chc) * (chw + PW_GAP);
        double oy = PW_GAP + (double)(i / chc) * (chh + PW_GAP);
        int64_t pb = ferro_path_begin(FERRO_FILL_NONZERO);
        for (int pt = 0; pt < PW_CHART_POINTS; pt++) {
            double px = ox + (double)pt * step, py = oy + chh * (1.0 - cp_chart_value(i, pt));
            if (pt == 0) ferro_path_figure(pb, px, py, false);
            else ferro_path_line_to(pb, px, py);
        }
        ferro_path_end_figure(pb, false);
        ci->geoms[i] = ferro_path_finish(pb);
        ci->pens[i] = sw->draw_chart_pens[i % 8];
    }
    FerroHandle ch_obj = ferro_create(cls.charts_cls);
    check(ferro_set_f64(ch_obj, G.p_width, s.pw), "w"); check(ferro_set_f64(ch_obj, G.p_height, s.ph), "h");
    check(ferro_object_set_data(ch_obj, ci, NULL), "d");
    check(ferro_add_child(p1, ch_obj), "add"); ferro_release(ch_obj);
    check(ferro_set_f64(p1, G.p_cleft, s.pw), "cl"); check(ferro_set_f64(p1, G.p_ctop, 0), "ct");
    check(ferro_add_child(patches, p1), "add"); ferro_release(p1);

    /* 2. Recolor */
    FerroHandle p2 = make_patch_box(s.pw, s.ph);
    s.recolor_turn = (CpInTurn){ s.pt.columns, s.pt.rows };
    s.recolor_tiles = (FerroHandle *)calloc((size_t)pt_count, sizeof(FerroHandle));
    for (int i = 0; i < pt_count; i++) {
        int c = (i + cp_inturn_step(s.recolor_turn, i, 0)) % 8;
        TileHandles t = make_tile(sw, s.pt.width, s.pt.height, s.pt.height, pad, sw->palette[c], i, false);
        check(ferro_set_f64(t.border, G.p_cleft, PW_GAP + (double)(i % s.pt.columns) * (s.pt.width + PW_GAP)), "cl");
        check(ferro_set_f64(t.border, G.p_ctop, PW_GAP + (double)(i / s.pt.columns) * (s.pt.height + PW_GAP)), "ct");
        check(ferro_add_child(p2, t.border), "add"); s.recolor_tiles[i] = t.border;
    }
    check(ferro_set_f64(p2, G.p_cleft, s.pw * 2.0), "cl"); check(ferro_set_f64(p2, G.p_ctop, 0), "ct");
    check(ferro_add_child(patches, p2), "add"); ferro_release(p2);

    /* 3. Cards */
    s.cards_patch = make_patch_box(s.pw, s.ph);
    s.cards_spec = cp_cards_spec(s.pt.columns, s.pt.rows, s.pt.height, s.ph);
    s.card_places = s.cards_spec.slots + 1;
    s.card_pool = (PatchCardH *)calloc((size_t)s.card_places, sizeof(PatchCardH));
    s.card_placed = (int *)calloc((size_t)s.card_places, sizeof(int));
    for (int i = 0; i < s.card_places; i++) {
        s.card_placed[i] = -1;
        PatchCardH *pc = &s.card_pool[i]; pc->id = -1;
        pc->title = make_text(s.pt.height * 0.30, sw->white, true);
        pc->header = ferro_create(G.t_border);
        check(ferro_set_f64(pc->header, G.p_width, cp_reorder_width(s.cards_spec.columns, s.pt.width)), "w");
        check(ferro_set_f64(pc->header, G.p_height, s.pt.height), "h");
        set_corner(pc->header, WALL_CORNER); set_thickness(pc->header, G.p_padding, pad, pad, pad, pad);
        check(ferro_set_bool(pc->header, G.p_clip, true), "cl"); check(ferro_add_child(pc->header, pc->title), "add");
        pc->root = ferro_create(G.t_stack); check(ferro_set_f64(pc->root, G.p_spacing, PW_GAP), "sp");
        set_thickness(pc->root, G.p_margin, PW_GAP, 0, PW_GAP, 0);
        pc->shift = ferro_create(G.t_translate);
        check(ferro_set_handle(pc->root, G.p_rtransform, pc->shift), "rt");
        check(ferro_add_child(pc->root, pc->header), "add");
        pc->n_tiles = s.cards_spec.columns * s.cards_spec.rows;
        pc->tiles = (TileHandles *)calloc((size_t)pc->n_tiles, sizeof(TileHandles));
        int ti = 0;
        for (int r = 0; r < s.cards_spec.rows; r++) {
            FerroHandle line = ferro_create(G.t_stack);
            check(ferro_set_i64(line, G.p_orient, ORIENT_HORIZONTAL), "o"); check(ferro_set_f64(line, G.p_spacing, PW_GAP), "sp");
            for (int c = 0; c < s.cards_spec.columns; c++) {
                TileHandles th = make_tile(sw, s.pt.width, s.pt.height, s.pt.height, pad, 0, -1, true);
                check(ferro_add_child(line, th.border), "add"); pc->tiles[ti++] = th;
            }
            check(ferro_add_child(pc->root, line), "add"); ferro_release(line);
        }
    }
    check(ferro_set_f64(s.cards_patch, G.p_cleft, 0), "cl"); check(ferro_set_f64(s.cards_patch, G.p_ctop, s.ph), "ct");
    check(ferro_add_child(patches, s.cards_patch), "add");

    /* 4. Reorder */
    FerroHandle p4 = make_patch_box(s.pw, s.ph);
    s.reorder_count = cp_reorder_count(pt_count);
    s.reorder_wrap = ferro_create(G.t_wrap);
    check(ferro_set_f64(s.reorder_wrap, G.p_item_sp, PW_GAP), "is"); check(ferro_set_f64(s.reorder_wrap, G.p_line_sp, PW_GAP), "ls");
    for (int i = 0; i < s.reorder_count; i++) {
        TileHandles t = make_tile(sw, cp_reorder_width(cp_reorder_units(i), s.pt.width), s.pt.height, s.pt.height, pad, sw->palette[i % 8], i, false);
        check(ferro_add_child(s.reorder_wrap, t.border), "add"); ferro_release(t.border);
    }
    FerroHandle rf = ferro_create(G.t_border);
    check(ferro_set_f64(rf, G.p_width, s.pw), "w"); check(ferro_set_f64(rf, G.p_height, s.ph), "h");
    set_thickness(rf, G.p_padding, PW_GAP, PW_GAP, PW_GAP, PW_GAP);
    check(ferro_add_child(rf, s.reorder_wrap), "add"); check(ferro_add_child(p4, rf), "add"); ferro_release(rf);
    check(ferro_set_f64(p4, G.p_cleft, s.pw), "cl"); check(ferro_set_f64(p4, G.p_ctop, s.ph), "ct");
    check(ferro_add_child(patches, p4), "add"); ferro_release(p4);

    /* 5. Deep */
    FerroHandle p5 = make_patch_box(s.pw, s.ph);
    s.deep_turn = (CpInTurn){ chc, chr };
    s.deep_numbers = (FerroHandle *)calloc((size_t)(chc * chr), sizeof(FerroHandle));
    for (int i = 0; i < chc * chr; i++) {
        FerroHandle num = make_text(s.pt.height * 0.30, sw->white, true);
        char db[8]; int dn = snprintf(db, sizeof db, "%03d", (i * 7 + cp_inturn_step(s.deep_turn, i, 0)) % 1000);
        set_str_n(num, G.p_text, db, (size_t)dn);
        FerroHandle inner = num;
        for (int lv = PW_DEPTH - 1; lv >= 0; lv--) {
            FerroHandle nest = ferro_create(G.t_border);
            check(ferro_set_handle(nest, G.p_bg, sw->palette[(i + lv) % 8]), "bg");
            set_thickness(nest, G.p_padding, pad, pad, pad, pad);
            check(ferro_add_child(nest, inner), "add");
            if (inner != num) ferro_release(inner);
            inner = nest;
        }
        check(ferro_set_f64(inner, G.p_width, chw), "w"); check(ferro_set_f64(inner, G.p_height, chh), "h");
        check(ferro_set_f64(inner, G.p_cleft, PW_GAP + (double)(i % chc) * (chw + PW_GAP)), "cl");
        check(ferro_set_f64(inner, G.p_ctop, PW_GAP + (double)(i / chc) * (chh + PW_GAP)), "ct");
        check(ferro_add_child(p5, inner), "add"); ferro_release(inner);
        s.deep_numbers[i] = num;
    }
    check(ferro_set_f64(p5, G.p_cleft, s.pw * 2.0), "cl"); check(ferro_set_f64(p5, G.p_ctop, s.ph), "ct");
    check(ferro_add_child(patches, p5), "add"); ferro_release(p5);

    /* 6. Scroll (batched FrameEncoder) */
    FerroHandle p6 = make_patch_box(s.pw, s.ph);
    s.scroll_total = cp_scroll_rows(s.pt.columns); s.scroll_visible = s.pt.rows;
    s.scroll_stack = ferro_create(G.t_stack); set_thickness(s.scroll_stack, G.p_margin, 0, PW_GAP, 0, 0);
    s.scroll_rows = (FerroHandle *)calloc((size_t)s.scroll_visible, sizeof(FerroHandle));
    for (int r = 0; r < s.scroll_visible; r++) {
        s.scroll_rows[r] = make_scroll_row_batched(&s.scroll_enc, s.pt, r);
        check(ferro_add_child(s.scroll_stack, s.scroll_rows[r]), "add");
    }
    check(ferro_add_child(p6, s.scroll_stack), "add");
    check(ferro_set_f64(p6, G.p_cleft, 0), "cl"); check(ferro_set_f64(p6, G.p_ctop, s.ph * 2.0), "ct");
    check(ferro_add_child(patches, p6), "add"); ferro_release(p6);

    /* 7. Paragraph */
    FerroHandle p7 = make_patch_box(s.pw, s.ph);
    s.para_words = pt_count * 3; s.para_changed = cp_para_changed(0, s.para_words);
    s.para_len = s.para_words > 0 ? (size_t)s.para_words * 6 - 1 : 0;
    s.para_buf = (char *)malloc(s.para_len + 2);
    for (int w = 0; w < s.para_words; w++) {
        if (w > 0) s.para_buf[(size_t)w * 6 - 1] = ' ';
        cp_para_patch(s.para_buf, w, w == s.para_changed ? 0 : w);
    }
    s.para_buf[s.para_len] = '\0';
    s.para_text = make_text(s.pt.height * 0.30, sw->white, false);
    check(ferro_set_f64(s.para_text, G.p_line_height, s.pt.height * 0.30 * 1.4), "lh");
    check(ferro_set_f64(s.para_text, G.p_width, s.pw - 2.0 * PW_GAP), "w");
    check(ferro_set_i64(s.para_text, G.p_wrapping, WRAP_WRAP), "wr");
    check(ferro_set_f64(s.para_text, G.p_cleft, PW_GAP), "cl"); check(ferro_set_f64(s.para_text, G.p_ctop, PW_GAP), "ct");
    set_str_n(s.para_text, G.p_text, s.para_buf, s.para_len);
    check(ferro_add_child(p7, s.para_text), "add");
    check(ferro_set_f64(p7, G.p_cleft, s.pw), "cl"); check(ferro_set_f64(p7, G.p_ctop, s.ph * 2.0), "ct");
    check(ferro_add_child(patches, p7), "add"); ferro_release(p7);

    /* 8. Pile */
    FerroHandle p8 = make_patch_box(s.pw, s.ph);
    int pic = s.pt.columns - 1 < 1 ? 1 : s.pt.columns - 1;
    int pir = s.pt.rows - 1 < 1 ? 1 : s.pt.rows - 1;
    s.pile_count = pic * pir;
    s.pile_tiles = (FerroHandle *)calloc((size_t)s.pile_count, sizeof(FerroHandle));
    for (int i = 0; i < s.pile_count; i++) {
        TileHandles t = make_tile(sw, chw, chh, s.pt.height, 0.0, sw->pile_trans[i % 8], i, false);
        check(ferro_set_f64(t.border, G.p_cleft, PW_GAP + (double)(i % pic) * (s.pt.width + PW_GAP)), "cl");
        check(ferro_set_f64(t.border, G.p_ctop, PW_GAP + (double)(i / pic) * (s.pt.height + PW_GAP)), "ct");
        check(ferro_add_child(p8, t.border), "add"); s.pile_tiles[i] = t.border;
    }
    s.pile_opaque = 0;
    check(ferro_set_handle(s.pile_tiles[0], G.p_bg, sw->pile_opaque), "op");
    check(ferro_set_f64(p8, G.p_cleft, s.pw * 2.0), "cl"); check(ferro_set_f64(p8, G.p_ctop, s.ph * 2.0), "ct");
    check(ferro_add_child(patches, p8), "add"); ferro_release(p8);

    /* 9. Chat pane */
    uint8_t gpx[32 * 32 * 4];
    for (int f = 0; f < 8; f++) {
        cp_gif_frame_rgba(f, gpx);
        s.chat_gif_bmps[f] = ferro_bitmap_from_pixels(32, 32, FERRO_PIXEL_RGBA8888, FERRO_ALPHA_OPAQUE, 128, gpx, (int64_t)sizeof gpx);
    }
    s.chat_list_stack = ferro_create(G.t_stack); set_thickness(s.chat_list_stack, G.p_margin, 8, 8, 8, 0);
    for (int i = 0; i < CHAT_TURN_LEN; i++) {
        ChatSlotH *cs = &s.chat_slots[i];
        cs->kind = cp_chat_block_kind(i); cs->last_turn = -1; cs->last_chars = 999999;
        if (cs->kind == CHAT_KIND_USER) {
            FerroHandle tb = make_text(CHAT_TEXT, sw->white, false); set_str(tb, G.p_text, cp_chat_block_text(i));
            check(ferro_set_f64(tb, G.p_line_height, CHAT_TEXT * 1.4), "lh"); check(ferro_set_i64(tb, G.p_wrapping, WRAP_WRAP), "wr");
            FerroHandle b = ferro_create(G.t_border); check(ferro_set_handle(b, G.p_bg, sw->chat_user), "bg");
            set_corner(b, 10.0); set_thickness(b, G.p_padding, 10, 6, 10, 6);
            check(ferro_set_i64(b, G.p_halign, 3), "ha"); set_thickness(b, G.p_margin, 0, 0, 0, 8);
            check(ferro_add_child(b, tb), "add"); cs->root = b; cs->text_obj = tb;
        } else if (cs->kind == CHAT_KIND_HEADING || cs->kind == CHAT_KIND_PARAGRAPH) {
            double sz = cs->kind == CHAT_KIND_HEADING ? CHAT_HEADING_TEXT : CHAT_TEXT;
            FerroHandle tb = make_text(sz, sw->white, cs->kind == CHAT_KIND_HEADING);
            check(ferro_set_f64(tb, G.p_line_height, sz * 1.4), "lh"); check(ferro_set_i64(tb, G.p_wrapping, WRAP_WRAP), "wr");
            set_thickness(tb, G.p_margin, 0, 0, 0, 8); cs->root = tb; cs->text_obj = tb;
        } else if (cs->kind == CHAT_KIND_CODE) {
            FerroHandle tb = make_text(CHAT_CODE_TEXT, sw->white, false);
            check(ferro_set_f64(tb, G.p_line_height, CHAT_CODE_TEXT * 1.4), "lh"); check(ferro_set_i64(tb, G.p_wrapping, WRAP_WRAP), "wr");
            FerroHandle b = ferro_create(G.t_border); check(ferro_set_handle(b, G.p_bg, sw->chat_panel), "bg");
            set_corner(b, 6.0); set_thickness(b, G.p_padding, 8, 8, 8, 8); set_thickness(b, G.p_margin, 0, 0, 0, 8);
            check(ferro_add_child(b, tb), "add"); cs->root = b; cs->text_obj = tb;
        } else if (cs->kind == CHAT_KIND_GIF) {
            FerroHandle img = ferro_create(G.t_image);
            check(ferro_set_f64(img, G.p_width, CHAT_GIF_SIZE), "w"); check(ferro_set_f64(img, G.p_height, CHAT_GIF_SIZE), "h");
            check(ferro_set_handle(img, G.p_source, s.chat_gif_bmps[0]), "src"); set_thickness(img, G.p_margin, 0, 0, 0, 8);
            cs->root = img; cs->gif_obj = img;
        } else if (cs->kind == CHAT_KIND_BUTTONS) {
            static const char *const BL[3] = { "Apply", "Show diff", "Dismiss" };
            FerroHandle row = ferro_create(G.t_stack);
            check(ferro_set_i64(row, G.p_orient, ORIENT_HORIZONTAL), "o"); check(ferro_set_f64(row, G.p_spacing, 6.0), "sp");
            set_thickness(row, G.p_margin, 0, 0, 0, 8);
            for (int k = 0; k < 3; k++) {
                FerroHandle btn = ferro_create(G.t_button); set_str(btn, G.p_content, BL[k]);
                check(ferro_add_child(row, btn), "add"); ferro_release(btn);
            }
            cs->root = row;
        } else { /* 6x4 TableBlock Grid */
            FerroHandle st = ferro_create(G.t_stack); set_thickness(st, G.p_margin, 0, 0, 0, 8);
            for (int r = 0; r < 6; r++) {
                FerroHandle line = ferro_create(G.t_grid); set_str(line, G.p_col_defs, "*,*,*,*");
                for (int c = 0; c < 4; c++) {
                    FerroHandle cell = make_text(CHAT_CODE_TEXT, sw->white, r == 0);
                    set_str(cell, G.p_text, TABLE_CELLS[r][c]);
                    check(ferro_set_f64(cell, G.p_line_height, CHAT_CODE_TEXT * 1.4), "lh");
                    check(ferro_set_i64(cell, G.p_grid_col, c), "gc");
                    check(ferro_add_child(line, cell), "add"); ferro_release(cell);
                }
                FerroHandle b = ferro_create(G.t_border);
                if (r == 0 || (r % 2) == 1) check(ferro_set_handle(b, G.p_bg, sw->chat_panel), "bg");
                set_thickness(b, G.p_padding, 6, 3, 6, 3);
                check(ferro_add_child(b, line), "add"); ferro_release(line);
                cs->table_rows[r] = b;
            }
            cs->root = st;
        }
    }
    s.chat_scroller = ferro_create(G.t_scroller);
    check(ferro_set_i64(s.chat_scroller, G.p_vscroll, 2), "vs"); /* Hidden = 2 */
    check(ferro_set_i64(s.chat_scroller, G.p_hscroll, 0), "hs"); /* Disabled = 0 */
    check(ferro_add_child(s.chat_scroller, s.chat_list_stack), "add");

    s.chat_spinner_tilt = ferro_create(G.t_rotate);
    FerroHandle sp = ferro_create(G.t_border);
    check(ferro_set_f64(sp, G.p_width, CHAT_SPINNER_SIZE), "w"); check(ferro_set_f64(sp, G.p_height, CHAT_SPINNER_SIZE), "h");
    set_corner(sp, CHAT_SPINNER_SIZE * 0.5); check(ferro_set_handle(sp, G.p_border_brush, sw->palette[5]), "bb");
    set_thickness(sp, G.p_border_thick, 2.5, 2.5, 2.5, 2.5);
    check(ferro_set_handle(sp, G.p_rtransform, s.chat_spinner_tilt), "rt");
    s.chat_status_tb = make_text(CHAT_TEXT, sw->white, false);
    check(ferro_set_f64(s.chat_status_tb, G.p_line_height, CHAT_TEXT * 1.4), "lh");
    FerroHandle sline = ferro_create(G.t_stack);
    check(ferro_set_i64(sline, G.p_orient, ORIENT_HORIZONTAL), "o"); check(ferro_set_f64(sline, G.p_spacing, 6.0), "sp");
    set_thickness(sline, G.p_margin, 8, 0, 8, 0); check(ferro_set_i64(sline, G.p_valign, 2), "va");
    check(ferro_add_child(sline, sp), "add"); check(ferro_add_child(sline, s.chat_status_tb), "add"); ferro_release(sp);
    FerroHandle sbar = ferro_create(G.t_border);
    check(ferro_set_handle(sbar, G.p_bg, sw->chat_panel), "bg"); check(ferro_set_i64(sbar, G.p_grid_row, 1), "gr");
    check(ferro_add_child(sbar, sline), "add"); ferro_release(sline);
    FerroHandle croot = ferro_create(G.t_grid);
    check(ferro_set_f64(croot, G.p_width, CHAT_WIDTH), "w"); check(ferro_set_handle(croot, G.p_bg, sw->chat_bg), "bg");
    set_str(croot, G.p_row_defs, "*,28"); check(ferro_set_i64(croot, G.p_grid_col, 1), "gc");
    check(ferro_add_child(croot, s.chat_scroller), "add"); check(ferro_add_child(croot, sbar), "add"); ferro_release(sbar);

    FerroHandle body = ferro_create(G.t_grid); set_str(body, G.p_col_defs, "*,320");
    check(ferro_set_i64(body, G.p_grid_row, 2), "gr");
    check(ferro_add_child(body, patches), "add"); check(ferro_add_child(body, croot), "add");
    ferro_release(patches); ferro_release(croot);

    s.root = ferro_create(G.t_grid); check(ferro_set_handle(s.root, G.p_bg, sw->wall_bg), "bg");
    set_str(s.root, G.p_row_defs, "56,24,*");
    FerroHandle top = make_top_bar(sw, "Patchwork");
    check(ferro_add_child(s.root, top), "add"); check(ferro_add_child(s.root, s.clock), "add"); check(ferro_add_child(s.root, body), "add");
    ferro_release(top); ferro_release(body);

    if (use_signals) {
        s.slot_clock = ferro_signal_new(FERRO_SIGNAL_TEXT);
        s.slot_spin = ferro_signal_new(FERRO_SIGNAL_F64);
        ferro_signal_bind(s.slot_clock, s.clock, G.p_text);
        ferro_signal_bind(s.slot_spin, s.chat_spinner_tilt, G.p_angle);
    }
    patchwork_on_frame(&s, sw, 0);
    return s;
}

static int env_int(const char *k, int def) {
    const char *v = getenv(k);
    return (v && *v) ? atoi(v) : def;
}
static double env_f64(const char *k, double def) {
    const char *v = getenv(k);
    return (v && *v) ? atof(v) : def;
}

int main(void) {
    const char *scenario = getenv("PERF_SCENARIO");
    if (!scenario || !*scenario) scenario = "gauntlet";
    int def_tier = strcmp(scenario, "wall") == 0 ? 20 : (strcmp(scenario, "patchwork") == 0 ? 17 : 16);
    int tier = env_int("PERF_TIER", def_tier);
    const char *mode = getenv("PERF_MODE");
    if (!mode || !*mode) mode = "direct";
    bool use_signals = strcmp(mode, "signals") == 0;
    int warmup = env_int("GATE_WARMUP", 60);
    int frames = env_int("GATE_FRAMES", 240);
    double scale = env_f64("GATE_SCALE", 2.0);
    const char *capture_path = getenv("PERF_CAPTURE_PATH");

    check(ferro_headless_init(FERRO_THEME_LIGHT, 0), "headless_init");
    init_ids();
    Swatches sw = make_swatches();
    CustomClasses cls = register_classes();

    FerroHandle window = ferro_create(G.t_window);
    int64_t t_setup0 = now_ns();
    double *mut_s = (double *)calloc((size_t)frames, sizeof(double));
    double *eng_s = (double *)calloc((size_t)frames, sizeof(double));
    double *wall_s = (double *)calloc((size_t)frames, sizeof(double));
    int64_t rendered_before = 0, rendered_after = 0;
    double setup_ms = 0.0;

    if (strcmp(scenario, "wall") == 0) {
        WallScreen scr = wall_build(&sw, tier, use_signals);
        check(ferro_set_handle(window, G.p_content, scr.root), "content");
        check(ferro_show(window), "show");
        check(ferro_headless_resize(window, WIN_WIDTH, WIN_HEIGHT, scale), "resize");
        ferro_headless_render(window);
        setup_ms = (double)(now_ns() - t_setup0) / 1e6;
        for (int k = 1; k <= warmup; k++) { wall_on_frame(&scr, k); ferro_headless_render(window); }
        rendered_before = ferro_headless_render(window);
        for (int i = 0; i < frames; i++) {
            int64_t t0 = now_ns();
            wall_on_frame(&scr, warmup + 1 + i);
            int64_t t1 = now_ns();
            rendered_after = ferro_headless_render(window);
            int64_t t2 = now_ns();
            mut_s[i] = (double)(t1 - t0) / 1e6;
            eng_s[i] = (double)(t2 - t1) / 1e6;
            wall_s[i] = (double)(t2 - t0) / 1e6;
        }
    } else if (strcmp(scenario, "patchwork") == 0) {
        PatchworkScreen scr = patchwork_build(&sw, cls, tier, use_signals);
        check(ferro_set_handle(window, G.p_content, scr.root), "content");
        check(ferro_show(window), "show");
        check(ferro_headless_resize(window, WIN_WIDTH, WIN_HEIGHT, scale), "resize");
        ferro_headless_render(window);
        setup_ms = (double)(now_ns() - t_setup0) / 1e6;
        for (int k = 1; k <= warmup; k++) { patchwork_on_frame(&scr, &sw, k); ferro_headless_render(window); }
        rendered_before = ferro_headless_render(window);
        for (int i = 0; i < frames; i++) {
            int64_t t0 = now_ns();
            patchwork_on_frame(&scr, &sw, warmup + 1 + i);
            int64_t t1 = now_ns();
            rendered_after = ferro_headless_render(window);
            int64_t t2 = now_ns();
            mut_s[i] = (double)(t1 - t0) / 1e6;
            eng_s[i] = (double)(t2 - t1) / 1e6;
            wall_s[i] = (double)(t2 - t0) / 1e6;
        }
    } else {
        GauntletScreen scr = gauntlet_build(&sw, cls, tier, scale, use_signals);
        check(ferro_set_handle(window, G.p_content, scr.root), "content");
        check(ferro_show(window), "show");
        check(ferro_headless_resize(window, WIN_WIDTH, WIN_HEIGHT, scale), "resize");
        ferro_headless_render(window);
        setup_ms = (double)(now_ns() - t_setup0) / 1e6;
        for (int k = 1; k <= warmup; k++) { gauntlet_on_frame(&scr, &sw, k); ferro_headless_render(window); }
        rendered_before = ferro_headless_render(window);
        for (int i = 0; i < frames; i++) {
            int64_t t0 = now_ns();
            gauntlet_on_frame(&scr, &sw, warmup + 1 + i);
            int64_t t1 = now_ns();
            rendered_after = ferro_headless_render(window);
            int64_t t2 = now_ns();
            mut_s[i] = (double)(t1 - t0) / 1e6;
            eng_s[i] = (double)(t2 - t1) / 1e6;
            wall_s[i] = (double)(t2 - t0) / 1e6;
        }
    }

    if (capture_path && *capture_path)
        check(ferro_headless_png_write(window, capture_path, (int64_t)strlen(capture_path)), "png");

    char bench_name[64];
    snprintf(bench_name, sizeof bench_name, "%s/%d", scenario, tier);
    cp_print_gate("C", bench_name, mode, scale, warmup, frames, setup_ms, mut_s, eng_s, wall_s,
                  rendered_after - rendered_before, ferro_handle_count());
    ferro_release(window);
    free(mut_s); free(eng_s); free(wall_s);
    return 0;
}
