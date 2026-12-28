/* Deterministic Cranpose benchmark data, math, formatting, bitmap generators, and
 * OverTimeStats / C_GATE reporter — bit-for-bit parity with `samples/GauntletBenchmark/`
 * and `samples/CApi/blood/cranpose_bench/`. */
#ifndef FERROUI_CRANPOSE_DATA_H
#define FERROUI_CRANPOSE_DATA_H

#include <math.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define WIN_WIDTH 1280.0
#define WIN_HEIGHT 820.0
#define ROLLING_WINDOW 16
#define POST_COUNT 5000
#define BAR_COUNT 24
#define CARD_ROWS_PER_CLUSTER 5
#define AVATAR_COUNT 8
#define AVATAR_SIZE 64
#define SPARK_POINTS 48
#define LAYER_COLUMNS 8

#define WALL_GAP 1.0
#define WALL_CLOCK_HEIGHT 24.0
#define WALL_CLOCK_TEXT 14.0
#define WALL_CORNER 2.0
#define WALL_CURSOR_WIDTH 2.0
#define WALL_BACKGROUND_ARGB 0xFF0F1220LL
#define WALL_WIDTH 1280.0
#define WALL_HEIGHT 740.0

#define PW_GAP 1.0
#define PW_PATCH_COLUMNS 3
#define PW_PATCH_ROWS 3
#define PW_JUMP 37LL
#define PW_CHART_POINTS 512
#define PW_CHART_STROKE 1.0
#define PW_CARD_FRAMES 32
#define PW_DEPTH 12
#define PW_PILE_ALPHA 0x99LL
#define PW_PILE_OPAQUE_ARGB 0xFF000000LL

#define CHAT_WIDTH 320.0
#define CHAT_TOKENS_PER_FRAME 4
#define CHAT_TOKEN_CHARS 6
#define CHAT_GIF_HOLD 2
#define CHAT_SPINNER_SIZE 16.0
#define CHAT_SPIN_DEGREES 12.0
#define CHAT_GIF_SIZE 64.0
#define CHAT_TEXT 12.0
#define CHAT_HEADING_TEXT 14.0
#define CHAT_CODE_TEXT 11.0
#define CHAT_BG_ARGB 0xFF14182BLL
#define CHAT_USER_ARGB 0xFF2B3A67LL
#define CHAT_PANEL_ARGB 0xFF0B0E1ALL
#define CHAT_TURN_LEN 15

#define GAUNTLET_SCROLL_PER_FRAME 3.0

/* Canonical FerroUI enum values (`bindings/model/ferroui-api.json`). */
#define ORIENT_HORIZONTAL 0
#define ORIENT_VERTICAL 1
#define WRAP_NONE 0
#define WRAP_WRAP 1
#define HALIGN_STRETCH 0
#define HALIGN_LEFT 1
#define HALIGN_CENTER 2
#define HALIGN_RIGHT 3
#define VALIGN_STRETCH 0
#define VALIGN_TOP 1
#define VALIGN_CENTER 2
#define VALIGN_BOTTOM 3
#define SCROLL_DISABLED 0
#define SCROLL_HIDDEN 2
#define STRETCH_UNIFORM_TO_FILL 3

enum {
    CHAT_KIND_USER = 0,
    CHAT_KIND_HEADING = 1,
    CHAT_KIND_PARAGRAPH = 2,
    CHAT_KIND_CODE = 3,
    CHAT_KIND_TABLE = 4,
    CHAT_KIND_GIF = 5,
    CHAT_KIND_BUTTONS = 6
};

static const int64_t PALETTE_ARGB[8] = {
    0xFFEF4444LL, 0xFFF97316LL, 0xFFEAB308LL, 0xFF22C55ELL,
    0xFF14B8A6LL, 0xFF3B82F6LL, 0xFF8B5CF6LL, 0xFFEC4899LL
};
static const char *const PALETTE_HEX[8] = {
    "#FFEF4444", "#FFF97316", "#FFEAB308", "#FF22C55E",
    "#FF14B8A6", "#FF3B82F6", "#FF8B5CF6", "#FFEC4899"
};
static const int64_t CHIP_BG_ARGB[8] = {
    0xFFFEE2E2LL, 0xFFFFEDD5LL, 0xFFFEF9C3LL, 0xFFDCFCE7LL,
    0xFFCCFBF1LL, 0xFFDBEAFELL, 0xFFEDE9FELL, 0xFFFCE7F3LL
};
static const char *const CHIP_BG_HEX[8] = {
    "#FFFEE2E2", "#FFFFEDD5", "#FFFEF9C3", "#FFDCFCE7",
    "#FFCCFBF1", "#FFDBEAFE", "#FFEDE9FE", "#FFFCE7F3"
};
static const int64_t GRADIENT_END_ARGB[8] = {
    0xFF7F1D1DLL, 0xFF7C2D12LL, 0xFF713F12LL, 0xFF14532DLL,
    0xFF134E4ALL, 0xFF1E3A8ALL, 0xFF4C1D95LL, 0xFF831843LL
};
static const int64_t LEVEL_BG_ARGB[2] = { 0xFFF1F5F9LL, 0xFFE2E8F0LL };

static const char *const WORDS[46] = {
    "lorem", "ipsum", "dolor", "sit", "amet", "consectetur", "adipiscing", "elit",
    "sed", "do", "eiusmod", "tempor", "incididunt", "ut", "labore", "et", "dolore",
    "magna", "aliqua", "enim", "ad", "minim", "veniam", "quis", "nostrud",
    "exercitation", "ullamco", "laboris", "nisi", "aliquip", "ex", "ea", "commodo",
    "consequat", "duis", "aute", "irure", "in", "reprehenderit", "voluptate",
    "velit", "esse", "cillum", "fugiat", "nulla", "pariatur"
};
static const char *const FIRST_NAMES[16] = {
    "Ada", "Linus", "Grace", "Alan", "Barbara", "Dennis", "Ken", "Margaret",
    "Edsger", "Donald", "Frances", "John", "Radia", "Tim", "Guido", "Bjarne"
};
static const char *const LAST_NAMES[16] = {
    "Lovelace", "Torvalds", "Hopper", "Turing", "Liskov", "Ritchie", "Thompson", "Hamilton",
    "Dijkstra", "Knuth", "Allen", "McCarthy", "Perlman", "Berners", "Rossum", "Stroustrup"
};
static const char *const TAGS[12] = {
    "#rust", "#kotlin", "#compose", "#android", "#gpu", "#layout",
    "#text", "#perf", "#wgpu", "#skia", "#ui", "#mobile"
};

typedef struct { uint32_t state; } CpRng;

static inline CpRng cp_rng_new(int32_t seed) {
    uint32_t st = ((uint32_t)seed * 0x9E3779B9u) ^ 0xA5A5A5A5u;
    CpRng r = { st == 0u ? 1u : st };
    return r;
}

static inline uint32_t cp_rng_next(CpRng *r) {
    uint32_t x = r->state;
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    r->state = x;
    return x;
}

static inline int32_t cp_rng_below(CpRng *r, int32_t bound) {
    return (int32_t)(cp_rng_next(r) % (uint32_t)bound);
}

static inline double cp_rng_unit(CpRng *r) {
    return (double)(cp_rng_next(r) >> 8) / 16777216.0;
}

typedef struct {
    int32_t id;
    char author[40];
    int color;
    char title[160];
    char body[512];
    char subtitle[64];
    const char *tag0;
    int tag0_color;
    const char *tag1;
    int tag1_color;
    const char *tag2;
    int tag2_color;
    char stat0[16];
    char stat1[16];
    char stat2[16];
} CpPost;

static void cp_compact_count(int32_t v, char *out, size_t cap) {
    if (v >= 1000) snprintf(out, cap, "%d.%dk", v / 1000, (v % 1000) / 100);
    else snprintf(out, cap, "%d", v);
}

static void cp_build_sentence(CpRng *rng, int32_t min_w, int32_t max_w, bool dot, char *out, size_t cap) {
    int32_t count = min_w + cp_rng_below(rng, max_w - min_w + 1);
    size_t pos = 0;
    for (int32_t i = 0; i < count; i++) {
        if (i > 0 && pos + 1 < cap) out[pos++] = ' ';
        const char *w = WORDS[cp_rng_below(rng, 46)];
        size_t wl = strlen(w);
        if (pos + wl + 2 >= cap) break;
        memcpy(out + pos, w, wl);
        if (i == 0 && out[pos] >= 'a' && out[pos] <= 'z') out[pos] = (char)(out[pos] - 32);
        pos += wl;
    }
    if (dot && pos + 1 < cap) out[pos++] = '.';
    out[pos] = '\0';
}

static CpPost *cp_make_posts(void) {
    CpPost *posts = (CpPost *)calloc(POST_COUNT, sizeof(CpPost));
    for (int32_t i = 0; i < POST_COUNT; i++) {
        CpRng rng = cp_rng_new(i + 1);
        const char *fn = FIRST_NAMES[cp_rng_below(&rng, 16)];
        const char *ln = LAST_NAMES[cp_rng_below(&rng, 16)];
        (void)cp_rng_below(&rng, 59);
        (void)cp_rng_below(&rng, 1000);
        int color = cp_rng_below(&rng, 8);
        CpPost *p = &posts[i];
        p->id = i;
        snprintf(p->author, sizeof p->author, "%s %s", fn, ln);
        p->color = color;
        cp_build_sentence(&rng, 4, 8, false, p->title, sizeof p->title);
        cp_build_sentence(&rng, 22, 38, true, p->body, sizeof p->body);
        for (int b = 0; b < BAR_COUNT; b++) (void)cp_rng_unit(&rng);
        int w0 = cp_rng_below(&rng, 12);
        int w1 = cp_rng_below(&rng, 12);
        int w2 = cp_rng_below(&rng, 12);
        p->tag0 = TAGS[w0]; p->tag0_color = w0 % 8;
        p->tag1 = TAGS[w1]; p->tag1_color = w1 % 8;
        p->tag2 = TAGS[w2]; p->tag2_color = w2 % 8;
        snprintf(p->subtitle, sizeof p->subtitle, "by %s . %s", p->author, p->tag0);
        cp_compact_count(cp_rng_below(&rng, 20000), p->stat0, sizeof p->stat0);
        cp_compact_count(cp_rng_below(&rng, 20000), p->stat1, sizeof p->stat1);
        cp_compact_count(cp_rng_below(&rng, 20000), p->stat2, sizeof p->stat2);
        (void)cp_rng_below(&rng, 20000);
    }
    return posts;
}

typedef struct {
    int columns;
    double scale;
    int tickers;
    int depth;
    int layers;
    int layer_rows;
} CpGauntletTier;

static CpGauntletTier cp_gauntlet_tier(int t) {
    static const CpGauntletTier TIERS[16] = {
        {  1, 1.00,   8,  6, 1,  2 }, {  2, 0.85,  12,  8, 1,  2 },
        {  2, 0.70,  16, 10, 2,  3 }, {  3, 0.60,  20, 12, 2,  3 },
        {  3, 0.50,  28, 14, 2,  4 }, {  4, 0.45,  36, 16, 3,  4 },
        {  4, 0.40,  44, 20, 3,  5 }, {  5, 0.35,  56, 24, 3,  5 },
        {  6, 0.30,  72, 28, 4,  6 }, {  7, 0.27,  96, 32, 4,  6 },
        {  8, 0.25, 120, 40, 4,  7 }, { 10, 0.20, 160, 48, 5,  7 },
        { 12, 0.18, 200, 56, 5,  8 }, { 14, 0.16, 240, 64, 5,  8 },
        { 16, 0.14, 300, 72, 6,  9 }, { 20, 0.12, 400, 80, 6, 10 }
    };
    if (t < 1) t = 1;
    if (t > 16) t = 16;
    return TIERS[t - 1];
}

typedef struct {
    char symbol[8];
    int32_t base_cents;
    int32_t swing_cents;
    int32_t step;
    int32_t phase;
} CpTicker;

static CpTicker *cp_make_tickers(int count) {
    CpRng rng = cp_rng_new(31337);
    CpTicker *out = (CpTicker *)calloc((size_t)count, sizeof(CpTicker));
    for (int i = 0; i < count; i++) {
        int len = 3 + cp_rng_below(&rng, 2);
        for (int k = 0; k < len; k++) out[i].symbol[k] = (char)('A' + cp_rng_below(&rng, 26));
        out[i].symbol[len] = '\0';
        out[i].base_cents = 1000 + cp_rng_below(&rng, 99000);
        out[i].swing_cents = 50 + cp_rng_below(&rng, 950);
        out[i].step = 1 + cp_rng_below(&rng, 9);
        out[i].phase = cp_rng_below(&rng, 2000);
    }
    return out;
}

static inline int32_t cp_abs_i32(int32_t x) { return x < 0 ? -x : x; }
static inline int32_t cp_triangle(int32_t value, int32_t period) {
    int32_t pos = ((value % period) + period) % period;
    return period / 2 - cp_abs_i32(pos - period / 2);
}
static inline int32_t cp_ticker_cents(const CpTicker *q, int32_t frame) {
    int32_t wave = cp_triangle(frame * q->step + q->phase, 2000);
    return q->base_cents + q->swing_cents * (wave - 500) / 500;
}
static inline double cp_ticker_share(int32_t base_c, int32_t swing_c, int32_t step, int32_t phase, int32_t frame) {
    int32_t wave = cp_triangle(frame * step + phase, 2000);
    int32_t cents = base_c + swing_c * (wave - 500) / 500;
    double raw = (double)(cents - base_c + swing_c) / (2.0 * (double)swing_c);
    return raw < 0.0 ? 0.0 : (raw > 1.0 ? 1.0 : raw);
}
static inline int cp_fmt_cents(int32_t cents, char *buf, size_t cap) {
    int32_t a = cp_abs_i32(cents);
    return snprintf(buf, cap, "%s%d.%02d", cents < 0 ? "-" : "", a / 100, a % 100);
}
static inline int cp_fmt_change(int32_t base_c, int32_t cents, char *buf, size_t cap) {
    int32_t bp = (cents - base_c) * 10000 / base_c;
    int32_t a = cp_abs_i32(bp);
    return snprintf(buf, cap, "%s%d.%02d%%", bp < 0 ? "-" : "+", a / 100, a % 100);
}
static inline int32_t cp_progress_permille(int32_t card, int32_t frame) { return (frame * 3 + card * 37) % 1000; }
static inline double cp_badge_degrees(int32_t card, int32_t frame) { return (double)cp_triangle(frame * 2 + card * 30, 40) * 0.5 - 5.0; }
static inline double cp_layer_x(int32_t layer, int32_t frame) { return (double)(48 + 28 * layer + cp_triangle(frame * 2 + layer * 37, 160) - 40); }
static inline double cp_layer_y(int32_t layer, int32_t frame) { return (double)(48 + 72 * layer + cp_triangle(frame + layer * 53, 120) - 30); }
static inline double cp_layer_degrees(int32_t layer, int32_t frame) { return (double)cp_triangle(frame + layer * 29, 48) * 0.5 - 6.0; }
static inline int cp_layer_cell_color(int32_t layer, int32_t cell) { return (layer * 3 + cell) % 8; }
static inline double cp_width_fraction(int32_t frame) { return 0.92 + 0.08 * (double)cp_triangle(frame * 3, 200) / 100.0; }
static inline double cp_spark_value(int32_t card, int32_t point, int32_t frame) {
    double phase = ((double)frame + (double)card * 7.0) * 0.11;
    return 0.5 + 0.38 * sin((double)point * 0.32 + phase) + 0.08 * sin((double)point * 1.7 + (double)card);
}

static void cp_wall_tier(int t, double *tw, double *th) {
    static const double W[20] = {64,54,46,40,34,30,26,22,19,16,14,12,10,8,7,6,5,5,4,3};
    static const double H[20] = {40,34,29,25,21,18,16,14,12,10, 9, 8, 7,6,5,4,4,3,3,3};
    if (t < 1) t = 1;
    if (t > 20) t = 20;
    *tw = W[t - 1]; *th = H[t - 1];
}
static inline int cp_wall_fit(double space, double tile) {
    int n = (int)floor((space - WALL_GAP) / (tile + WALL_GAP));
    return n < 1 ? 1 : n;
}
static inline void cp_wall_label(int32_t idx, char out[8]) {
    int v = idx < 0 ? 0 : idx;
    out[0] = (char)('0' + (v / 10000) % 10);
    out[1] = (char)('0' + (v / 1000) % 10);
    out[2] = (char)('0' + (v / 100) % 10);
    out[3] = (char)('0' + (v / 10) % 10);
    out[4] = (char)('0' + v % 10);
    out[5] = '\0';
}
static inline void cp_wall_value(int32_t idx, char out[8]) {
    uint32_t h = ((uint32_t)idx * 2654435761u) >> 22;
    int v = (int)(h % 1000u);
    out[0] = (char)('0' + (v / 100) % 10);
    out[1] = (char)('0' + (v / 10) % 10);
    out[2] = (char)('0' + v % 10);
    out[3] = '\0';
}
static inline int32_t cp_wall_cursor(int32_t frame, int32_t tiles) {
    int64_t t = tiles < 1 ? 1 : tiles;
    return (int32_t)(((int64_t)frame * 37LL) % t);
}

typedef struct { int columns, rows; double width, height; } CpPatchTiles;
typedef struct { int columns, rows; } CpInTurn;
static inline int cp_inturn_step(CpInTurn t, int idx, int frame) {
    int c = t.columns < 1 ? 1 : t.columns;
    int r = t.rows < 1 ? 1 : t.rows;
    return (idx / c + frame) / r;
}
static inline int cp_inturn_changed_row(CpInTurn t, int frame) {
    return (t.rows - (frame % t.rows)) % t.rows;
}
static inline CpPatchTiles cp_pw_tiles(double tw, double th, double pw, double ph) {
    int c = (int)floor((pw - PW_GAP) / (tw + PW_GAP));
    int r = (int)floor((ph - PW_GAP) / (th + PW_GAP));
    CpPatchTiles pt = { c < 1 ? 1 : c, r < 1 ? 1 : r, tw, th };
    return pt;
}
typedef struct { int columns, rows, slots; double height; } CpCardsSpec;
static inline CpCardsSpec cp_cards_spec(int cols, int rows, double th, double ph) {
    int cr = rows / 4 < 1 ? 1 : rows / 4;
    double h = th + (double)cr * (th + PW_GAP);
    int sl = (int)((ph - PW_GAP) / (h + PW_GAP));
    CpCardsSpec s = { cols, cr, sl < 1 ? 1 : sl, h };
    return s;
}
static inline bool cp_cards_place(CpCardsSpec c, int place, int frame, int *out_id, double *out_top) {
    int moves = frame / PW_CARD_FRAMES;
    double along = (double)(frame % PW_CARD_FRAMES) / (double)PW_CARD_FRAMES;
    double pitch = c.height + PW_GAP;
    int came = (moves + 1) / 2 + (moves + 1) % 2;
    if (moves % 2 == 0) {
        int id = came + c.slots - 1 - place;
        if (id < 0) return false;
        *out_id = id;
        *out_top = PW_GAP + ((double)place - 1.0 + along) * pitch;
        return true;
    }
    if (place >= c.slots) return false;
    int other = 2 < c.slots - 1 ? 2 : c.slots - 1;
    double t = 2.0 * along - 1.0;
    double reach = (double)other * pitch * (1.0 - fabs(t));
    double moved = place == 0 ? reach : (place == other ? -reach : 0.0);
    *out_id = came + c.slots - 1 - place;
    *out_top = PW_GAP + (double)place * pitch + moved;
    return true;
}
static inline double cp_chart_value(int idx, int pt) {
    double at = (double)pt * 0.125;
    return 0.5 + 0.38 * sin(at * 0.32 + (double)idx * 0.77) + 0.08 * sin(at * 1.7 + (double)idx);
}
static inline int cp_reorder_count(int tiles) { int n = tiles * 2 / 5; return n < 1 ? 1 : n; }
static inline int cp_reorder_swap(int frame, int count) {
    int64_t d = count - 1 < 1 ? 1 : count - 1;
    return (int)(((int64_t)frame * PW_JUMP) % d);
}
static inline int cp_reorder_units(int item) {
    uint32_t h = ((uint32_t)item * 2654435761u) >> 22;
    return (int)(h % 3u) + 1;
}
static inline double cp_reorder_width(int units, double tw) { return (double)units * tw + (double)(units - 1) * PW_GAP; }
static inline int cp_scroll_rows(int cols) { return 100000 / (cols < 1 ? 1 : cols); }
static inline int cp_scroll_first(int frame, int total, int vis) {
    int span = total - vis < 0 ? 0 : total - vis;
    return frame % (span + 1);
}
static inline int cp_para_changed(int frame, int words) {
    int64_t w = words < 1 ? 1 : words;
    return (int)(((int64_t)frame * PW_JUMP) % w);
}
static inline void cp_para_patch(char *buf, int word, int num) {
    if (num < 0 || num >= 100000) return;
    char *p = buf + (size_t)word * 6;
    p[4] = (char)('0' + num % 10); num /= 10;
    p[3] = (char)('0' + num % 10); num /= 10;
    p[2] = (char)('0' + num % 10); num /= 10;
    p[1] = (char)('0' + num % 10); num /= 10;
    p[0] = (char)('0' + num % 10);
}

static int cp_chat_block_kind(int slot) {
    int s = slot % CHAT_TURN_LEN;
    if (s == 0) return CHAT_KIND_USER;
    if (s == 1 || s == 4) return CHAT_KIND_HEADING;
    if (s == 8) return CHAT_KIND_CODE;
    if (s == 10) return CHAT_KIND_TABLE;
    if (s == 11) return CHAT_KIND_GIF;
    if (s == 13) return CHAT_KIND_BUTTONS;
    return CHAT_KIND_PARAGRAPH;
}

static const char *cp_chat_block_text(int slot) {
    static const char *const T[15] = {
        "Why does the list stutter when one row changes?",
        "What happens in a frame",
        "The list stutters because a small change starts a large amount of work. The row that changed shows a counter, and the counter gets a new value on every frame. The row measures its text again, which is right, because the text is new. The row then tells its parent that its size may have changed. The parent does not check whether the size really changed. It measures and places every one of its children again, the ones on the screen and the ones kept ready beyond its edges. Each child measures its own text again, although none of that text changed. A frame that should cost one row costs the whole list, and the cost grows with the number of rows, not with the size of the change.",
        "The profile shows the same thing from the other side. Most of the frame goes to text shaping, and nearly all of the shaped strings are equal to the strings of the frame before. The cache of shaped text does not help, because the list asks for each string at a width that differs by a fraction of a point from the width of the last frame, so every lookup misses. Drawing takes a small part of the frame and does not change, because the picture is almost the same.",
        "Three things to change",
        "- Give the row a fixed height. A row whose size cannot change needs no new layout of its parent, so the work stops at the row.",
        "- Round the width that the list passes to its rows to whole points. Equal strings then meet equal widths, and the cache of shaped text answers.",
        "- Read the counter in the draw phase where the toolkit allows it. A value that changes only what is drawn should not start composition or layout.",
        "// Measure only the row that changed.\nfn relayout(rows: &mut [Row], dirty: usize) -> f32 {\n    let row = &mut rows[dirty];\n    if row.width == 320.0 {\n        return row.height;\n    }\n    row.label = \"measured\";\n    row.height = row.measure(320.0);\n    row.height\n}\n\n// A row of fixed height ends the pass.\nfn place(rows: &mut [Row], first: usize) {\n    let mut top = 0.0;\n    for row in &mut rows[first..] {\n        row.top = top;\n        top = top + row.height;\n    }\n}\n",
        "With the boundary in place the frame lays out one row and leaves the others alone. I ran the list of two thousand rows before and after the change, on the same device and at the same scroll position. These are the passes of one frame, as the median of three hundred frames:",
        "",
        "",
        "Drawing is now the largest pass, and it did not move. The next step is to keep the drawing of the rows that did not change and to draw only the row with the counter. That needs a look at how the list records its rows, which I have not read yet. The picture above turns while the benchmark runs; it stops when the run ends. Tell me whether to apply the three changes, or to show the diff first.",
        "",
        "Waiting for your answer."
    };
    return T[slot % CHAT_TURN_LEN];
}

static int cp_chat_block_tokens(int slot) {
    int k = cp_chat_block_kind(slot);
    if (k == CHAT_KIND_HEADING || k == CHAT_KIND_PARAGRAPH || k == CHAT_KIND_CODE) {
        int n = (int)strlen(cp_chat_block_text(slot));
        return (n + CHAT_TOKEN_CHARS - 1) / CHAT_TOKEN_CHARS;
    }
    if (k == CHAT_KIND_TABLE) return 6;
    return 1;
}

static const char *cp_chat_doing(int slot) {
    int k = cp_chat_block_kind(slot);
    if (k == CHAT_KIND_USER) return "Reading";
    if (k == CHAT_KIND_HEADING || k == CHAT_KIND_PARAGRAPH) return "Writing";
    if (k == CHAT_KIND_CODE) return "Writing code";
    if (k == CHAT_KIND_TABLE) return "Filling the table";
    if (k == CHAT_KIND_GIF) return "Drawing";
    return "Waiting";
}

typedef struct { int count, block, shown; } CpChatToken;

static CpChatToken cp_chat_token_after(int count_in) {
    int count = count_in < 1 ? 1 : count_in;
    int starts[CHAT_TURN_LEN];
    int total = 0;
    for (int i = 0; i < CHAT_TURN_LEN; i++) {
        starts[i] = total;
        total += cp_chat_block_tokens(i);
    }
    int idx = count - 1;
    int turn = idx / total;
    int within = idx % total;
    int b = CHAT_TURN_LEN - 1;
    while (starts[b] > within) b--;
    CpChatToken tok = { count, turn * CHAT_TURN_LEN + b, within - starts[b] + 1 };
    return tok;
}

static const char *const TABLE_CELLS[6][4] = {
    { "Pass", "Before", "After", "Change" },
    { "Compose", "1.92 ms", "0.31 ms", "-84%" },
    { "Measure", "4.70 ms", "0.22 ms", "-95%" },
    { "Place", "1.18 ms", "0.09 ms", "-92%" },
    { "Draw", "2.46 ms", "2.41 ms", "-2%" },
    { "Frame", "10.26 ms", "3.03 ms", "-70%" }
};

static void cp_avatar_rgba(int idx, uint8_t *out) {
    static const int P[8][6] = {
        {0xEF,0x44,0x44, 0x7F,0x1D,0x1D}, {0xF9,0x73,0x16, 0x7C,0x2D,0x12},
        {0xEA,0xB3,0x08, 0x71,0x3F,0x12}, {0x22,0xC5,0x5E, 0x14,0x53,0x2D},
        {0x14,0xB8,0xA6, 0x13,0x4E,0x4A}, {0x3B,0x82,0xF6, 0x1E,0x3A,0x8A},
        {0x8B,0x5C,0xF6, 0x4C,0x1D,0x95}, {0xEC,0x48,0x99, 0x83,0x18,0x43}
    };
    const int *c = P[idx % 8];
    for (int y = 0; y < AVATAR_SIZE; y++) {
        for (int x = 0; x < AVATAR_SIZE; x++) {
            int t = (x + y) * 255 / (AVATAR_SIZE * 2 - 2);
            int inv = 255 - t;
            uint8_t *px = out + (size_t)(y * AVATAR_SIZE + x) * 4;
            px[0] = (uint8_t)((c[0] * inv + c[3] * t) / 255);
            px[1] = (uint8_t)((c[1] * inv + c[4] * t) / 255);
            px[2] = (uint8_t)((c[2] * inv + c[5] * t) / 255);
            px[3] = 255;
        }
    }
}

static void cp_gif_frame_rgba(int f, uint8_t *out) {
    const int size = 32;
    const double center = 16.0;
    const double angle = (double)f * 6.283185307179586 / 8.0;
    const double dx = cos(angle) * 9.0;
    const double dy = sin(angle) * 9.0;
    for (int y = 0; y < size; y++) {
        for (int x = 0; x < size; x++) {
            double px = (double)x + 0.5 - center;
            double py = (double)y + 0.5 - center;
            double dist = sqrt(px * px + py * py);
            double dot = sqrt((px - dx) * (px - dx) + (py - dy) * (py - dy));
            uint8_t *p = out + (size_t)(y * size + x) * 4;
            if (dot <= 4.0) { p[0] = 96; p[1] = 165; p[2] = 250; p[3] = 255; }
            else if (fabs(dist - 9.0) <= 2.0) { p[0] = 51; p[1] = 65; p[2] = 85; p[3] = 255; }
            else { p[0] = 15; p[1] = 23; p[2] = 42; p[3] = 255; }
        }
    }
}

typedef struct {
    double mean_ms, p50_ms, p95_ms, p99_ms, max_ms;
    double worst_window_ms, drift_ratio, spike_pct;
    uint64_t spike_count;
} CpOverTimeStats;

static int cp_cmp_f64(const void *a, const void *b) {
    double x = *(const double *)a, y = *(const double *)b;
    return (x > y) - (x < y);
}

static CpOverTimeStats cp_compute_overtime(const double *samples, int n) {
    CpOverTimeStats st;
    memset(&st, 0, sizeof st);
    if (n <= 0) { st.drift_ratio = 1.0; return st; }
    double *sorted = (double *)malloc((size_t)n * sizeof(double));
    double total = 0.0;
    for (int i = 0; i < n; i++) { sorted[i] = samples[i]; total += samples[i]; }
    qsort(sorted, (size_t)n, sizeof(double), cp_cmp_f64);
    st.mean_ms = total / (double)n;
    st.p50_ms = sorted[n / 2];
    int i95 = (int)ceil((double)(n - 1) * 0.95);
    int i99 = (int)ceil((double)(n - 1) * 0.99);
    if (i95 >= n) i95 = n - 1;
    if (i99 >= n) i99 = n - 1;
    st.p95_ms = sorted[i95];
    st.p99_ms = sorted[i99];
    st.max_ms = sorted[n - 1];
    free(sorted);

    int win = ROLLING_WINDOW < n ? ROLLING_WINDOW : n;
    double wsum = 0.0;
    for (int i = 0; i < win; i++) wsum += samples[i];
    double worst = wsum / (double)win;
    for (int i = win; i < n; i++) {
        wsum += samples[i] - samples[i - win];
        double m = wsum / (double)win;
        if (m > worst) worst = m;
    }
    st.worst_window_ms = worst;

    int q = n / 4 < 1 ? 1 : n / 4;
    double esum = 0.0, lsum = 0.0;
    for (int i = 0; i < q; i++) { esum += samples[i]; lsum += samples[n - q + i]; }
    double early = esum / (double)q;
    double late = lsum / (double)q;
    st.drift_ratio = early > 1e-6 ? late / early : 1.0;

    double thresh = st.p50_ms * 2.0 > st.p50_ms + 4.0 ? st.p50_ms * 2.0 : st.p50_ms + 4.0;
    uint64_t spikes = 0;
    for (int i = 0; i < n; i++) if (samples[i] > thresh) spikes++;
    st.spike_count = spikes;
    st.spike_pct = (double)spikes * 100.0 / (double)n;
    return st;
}

static void cp_print_gate(
    const char *prefix,
    const char *bench,
    const char *mode,
    double scale,
    int warmup,
    int frames,
    double setup_ms,
    const double *mut_s,
    const double *eng_s,
    const double *wall_s,
    int64_t rendered,
    int64_t live_handles
) {
    CpOverTimeStats ms = cp_compute_overtime(mut_s, frames);
    CpOverTimeStats es = cp_compute_overtime(eng_s, frames);
    CpOverTimeStats ws = cp_compute_overtime(wall_s, frames);
    double fps = ws.mean_ms > 1e-6 ? 1000.0 / ws.mean_ms : 0.0;
    int pw = (int)(WIN_WIDTH * scale), ph = (int)(WIN_HEIGHT * scale);
    printf("%s_GATE {\"bench\":\"%s\",\"mode\":\"%s\",\"frames\":%d,\"warmup\":%d,\"scale\":%.1f,"
           "\"setup_ms\":%.2f,\"mutate_ms_per_frame\":%.4f,\"engine_ms_per_frame\":%.4f,"
           "\"wall_ms_per_frame\":%.4f,\"fps\":%.1f,\"rendered\":%lld,\"live_handles\":%lld,"
           "\"wall_p50_ms\":%.4f,\"wall_p95_ms\":%.4f,\"wall_p99_ms\":%.4f,\"wall_max_ms\":%.4f,"
           "\"mutate_p95_ms\":%.4f,\"engine_p95_ms\":%.4f,\"worst_window_ms\":%.4f,"
           "\"drift_ratio\":%.4f,\"spike_count\":%llu,\"spike_pct\":%.2f}\n",
           prefix, bench, mode, frames, warmup, scale, setup_ms,
           ms.mean_ms, es.mean_ms, ws.mean_ms, fps, (long long)rendered, (long long)live_handles,
           ws.p50_ms, ws.p95_ms, ws.p99_ms, ws.max_ms, ms.p95_ms, es.p95_ms,
           ws.worst_window_ms, ws.drift_ratio, (unsigned long long)ws.spike_count, ws.spike_pct);
    printf("%s (%s, %dx%d): setup=%.2fms | mutate=%.4fms + engine=%.4fms = wall=%.4fms (%.1f fps) | "
           "p50=%.4fms p95=%.4fms p99=%.4fms max=%.4fms worst16=%.4fms drift=%.4fx spikes=%.2f%% | handles=%lld\n",
           bench, mode, pw, ph, setup_ms, ms.mean_ms, es.mean_ms, ws.mean_ms, fps,
           ws.p50_ms, ws.p95_ms, ws.p99_ms, ws.max_ms, ws.worst_window_ms, ws.drift_ratio, ws.spike_pct,
           (long long)live_handles);
}

#endif
