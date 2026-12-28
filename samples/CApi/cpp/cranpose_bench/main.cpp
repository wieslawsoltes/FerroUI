// C++17 Cranpose benchmark suite over `bindings/cpp/full/ferroui.hpp` (Issue #2551, Epic #2549).
// Uses idiomatic RAII C++ wrappers (`ferroui::Border`, `TextBlock`, `StackPanel`, `Grid`, `Canvas`,
// `WrapPanel`, `Bitmap`, `SignalTable`, `FrameEncoder`, `ferroui::headless::*`, typed enums) with
// 1:1 structural parity against Rust `samples/GauntletBenchmark/`, Blood, and direct C11.

#include <chrono>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <memory>
#include <string>
#include <string_view>
#include <utility>
#include <vector>

#include "ferroui.hpp"
#include "cranpose_data.h"

using namespace ferroui;

namespace {

inline std::int64_t now_ns() noexcept {
    using namespace std::chrono;
    return duration_cast<nanoseconds>(steady_clock::now().time_since_epoch()).count();
}

inline void check_rc(FerroStatus rc) { detail::check(rc); }

struct ExtraProps {
    std::int64_t row_defs = 0;
    std::int64_t col_defs = 0;
};
ExtraProps EP;

inline void set_handle(const Object& obj, std::int64_t prop, const Object& val) {
    check_rc(ferro_set_handle(obj.handle(), prop, val.handle()));
}
inline void set_str(const Object& obj, std::int64_t prop, std::string_view sv) {
    check_rc(ferro_set_str(obj.handle(), prop, sv.data(), static_cast<std::int64_t>(sv.size())));
}
inline void set_thickness(const Object& obj, std::int64_t prop, double l, double t, double r, double b) {
    FerroValue v{};
    v.kind = FERRO_VALUE_THICKNESS;
    v.data.thickness = {l, t, r, b};
    check_rc(ferro_set_value(obj.handle(), prop, &v));
}
inline void set_corner(const Object& obj, double r) {
    char buf[32];
    int n = std::snprintf(buf, sizeof buf, "%.4g", r);
    set_str(obj, props::corner_radius, std::string_view(buf, static_cast<std::size_t>(n)));
}
SolidColorBrush make_brush(std::int64_t argb) {
    auto b = SolidColorBrush::create();
    FerroValue v{};
    v.kind = FERRO_VALUE_COLOR;
    v.data.integer = argb;
    check_rc(ferro_set_value(b.handle(), props::color, &v));
    return b;
}

struct Swatches {
    SolidColorBrush white, black, ink, body, muted, hairline, up, down, surface, top_bar, subtitle;
    SolidColorBrush wall_bg, layer_bg, nested_bg, pile_opaque, chat_bg, chat_user, chat_panel;
    std::vector<SolidColorBrush> palette, chip_bg, gradient_end, level_bg, pile_trans;
    std::int64_t draw_hairline = 0;
    std::int64_t draw_palette[8]{};
    std::int64_t draw_chart_pens[8]{};

    static Swatches create() {
        Swatches s{
            make_brush(0xFFFFFFFFLL), make_brush(0xFF000000LL), make_brush(0xFF0F172ALL),
            make_brush(0xFF334155LL), make_brush(0xFF64748BLL), make_brush(0xFFE2E8F0LL),
            make_brush(0xFF15803DLL), make_brush(0xFFB91C1CLL), make_brush(0xFFF1F5F9LL),
            make_brush(0xFF0F172ALL), make_brush(0xFF94A3B8LL), make_brush(WALL_BACKGROUND_ARGB),
            make_brush(0xC01E293BLL), make_brush(0xE6FFFFFFLL), make_brush(PW_PILE_OPAQUE_ARGB),
            make_brush(CHAT_BG_ARGB), make_brush(CHAT_USER_ARGB), make_brush(CHAT_PANEL_ARGB),
            {}, {}, {}, {}, {}, 0, {}, {}
        };
        s.draw_hairline = ferro_draw_brush(0xFFE2E8F0LL);
        for (int i = 0; i < 8; i++) {
            s.palette.push_back(make_brush(PALETTE_ARGB[i]));
            s.chip_bg.push_back(make_brush(CHIP_BG_ARGB[i]));
            s.gradient_end.push_back(make_brush(GRADIENT_END_ARGB[i]));
            s.pile_trans.push_back(make_brush((PALETTE_ARGB[i] & 0x00FFFFFFLL) | (PW_PILE_ALPHA << 24)));
            s.draw_palette[i] = ferro_draw_brush(PALETTE_ARGB[i]);
            s.draw_chart_pens[i] = ferro_draw_pen(PALETTE_ARGB[i], PW_CHART_STROKE);
        }
        s.level_bg.push_back(make_brush(LEVEL_BG_ARGB[0]));
        s.level_bg.push_back(make_brush(LEVEL_BG_ARGB[1]));
        return s;
    }
};

TextBlock make_text(double sz, const SolidColorBrush& fg, bool bold) {
    auto tb = TextBlock::create();
    tb.font_size(sz);
    set_handle(tb, props::foreground, fg);
    if (bold) tb.font_weight("Bold");
    return tb;
}

TextBlock make_paragraph(double sz, const SolidColorBrush& fg, std::int64_t max_lines, bool bold) {
    auto tb = make_text(sz, fg, bold);
    check_rc(ferro_set_f64(tb.handle(), props::line_height, sz * 1.4));
    check_rc(ferro_set_i64(tb.handle(), props::max_lines, max_lines));
    check_rc(ferro_set_i64(tb.handle(), props::text_wrapping, static_cast<std::int64_t>(TextWrapping::Wrap)));
    set_str(tb, props::text_trimming, "CharacterEllipsis");
    return tb;
}

Border make_top_bar(const Swatches& sw, std::string_view title_txt) {
    auto t = make_text(18.0, sw.white, true);
    t.text(title_txt);
    auto sub = make_text(12.0, sw.subtitle, false);
    sub.text("FerroUI C++17 C ABI Cranpose Benchmark");
    auto col = StackPanel::create();
    col.vertical_alignment(VerticalAlignment::Center);
    col.add_child(t);
    col.add_child(sub);
    auto bar = Border::create();
    set_handle(bar, props::background, sw.top_bar);
    set_thickness(bar, props::padding, 16.0, 0.0, 16.0, 0.0);
    bar.add_child(col);
    return bar;
}

// ==================== CUSTOM CONTROLS ====================
struct BarInst {
    int kind = 0;
    double radius = 0.0;
    std::int64_t track_brush = 0;
    std::int64_t fill_brush = 0;
    std::int32_t base_cents = 0, swing_cents = 0, step = 0, phase = 0, card = 0, frame = 0;
};

struct SparkInst {
    std::int32_t card = 0, frame = 0;
    std::int64_t fill_brush = 0, line_pen = 0;
};

struct ChartsInst {
    std::vector<FerroHandle> geoms;
    std::vector<std::int64_t> pens;
    ~ChartsInst() {
        for (FerroHandle g : geoms) if (g) ferro_release(g);
    }
};

FerroStatus bar_render(void* data, FerroHandle obj, std::int64_t ctx) {
    auto* st = static_cast<BarInst*>(data);
    if (!st) return FERRO_OK;
    double w = ferro_layout_bounds_width(obj), h = ferro_layout_bounds_height(obj);
    if (w <= 0.0 || h <= 0.0) return FERRO_OK;
    FerroStatus rc = ferro_draw_rect(ctx, 0.0, 0.0, w, h, st->radius, st->radius, st->track_brush, 0);
    if (rc != FERRO_OK) return rc;
    double share = st->kind == 0
        ? cp_ticker_share(st->base_cents, st->swing_cents, st->step, st->phase, st->frame)
        : static_cast<double>(cp_progress_permille(st->card, st->frame)) / 1000.0;
    double fw = w * share;
    if (fw > 0.0) return ferro_draw_rect(ctx, 0.0, 0.0, fw, h, st->radius, st->radius, st->fill_brush, 0);
    return FERRO_OK;
}

FerroStatus spark_render(void* data, FerroHandle obj, std::int64_t ctx) {
    auto* st = static_cast<SparkInst*>(data);
    if (!st) return FERRO_OK;
    double w = ferro_layout_bounds_width(obj), h = ferro_layout_bounds_height(obj);
    if (w <= 0.0 || h <= 0.0) return FERRO_OK;
    double step = w / static_cast<double>(SPARK_POINTS - 1);
    std::int64_t ab = ferro_path_begin(FERRO_FILL_NONZERO);
    std::int64_t sb = ferro_path_begin(FERRO_FILL_NONZERO);
    if (ab <= 0 || sb <= 0) return FERRO_OK;
    ferro_path_figure(ab, 0.0, h, true);
    for (int i = 0; i < SPARK_POINTS; i++) {
        double px = static_cast<double>(i) * step;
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

FerroStatus charts_render(void* data, FerroHandle, std::int64_t ctx) {
    auto* st = static_cast<ChartsInst*>(data);
    if (!st) return FERRO_OK;
    for (std::size_t i = 0; i < st->geoms.size(); i++) {
        if (st->geoms[i]) ferro_draw_geometry(ctx, st->geoms[i], 0, st->pens[i]);
    }
    return FERRO_OK;
}

struct CustomClasses {
    std::int64_t bar_cls = 0, bar_frame_prop = 0;
    std::int64_t spark_cls = 0, spark_frame_prop = 0;
    std::int64_t charts_cls = 0;
};

CustomClasses register_classes() {
    CustomClasses c;
    c.bar_cls = ferro_class_register("CppCranposeBar", 14, FERRO_BASE_CONTROL);
    c.bar_frame_prop = ferro_property_register(c.bar_cls, "Frame", 5, FERRO_SIGNAL_I64, 0.0, "", FERRO_PROPERTY_AFFECTS_RENDER);
    check_rc(ferro_class_on_render(c.bar_cls, bar_render));
    c.spark_cls = ferro_class_register("CppCranposeSparkline", 20, FERRO_BASE_CONTROL);
    c.spark_frame_prop = ferro_property_register(c.spark_cls, "Frame", 5, FERRO_SIGNAL_I64, 0.0, "", FERRO_PROPERTY_AFFECTS_RENDER);
    check_rc(ferro_class_on_render(c.spark_cls, spark_render));
    c.charts_cls = ferro_class_register("CppCranposeCharts", 17, FERRO_BASE_CONTROL);
    check_rc(ferro_class_on_render(c.charts_cls, charts_render));
    return c;
}

struct TileHandles {
    Border border;
    TextBlock label;
    TextBlock value;
    Border spot;
};

TileHandles make_tile(const Swatches& sw, double w, double h, double text_h, double pad,
                      const SolidColorBrush* bg, std::int32_t idx, bool keep) {
    auto lbl = make_text(text_h * 0.30, sw.white, true);
    auto val = make_text(text_h * 0.26, sw.white, false);
    double dot = text_h * 0.22;
    auto spot = Border::create();
    spot.width(dot).height(dot).vertical_alignment(VerticalAlignment::Center);
    set_corner(spot, dot * 0.5);
    auto line = StackPanel::create();
    line.orientation(Orientation::Horizontal).spacing(dot * 0.5);
    line.add_child(spot); line.add_child(val);
    auto content = StackPanel::create();
    content.add_child(lbl); content.add_child(line);
    auto b = Border::create();
    b.width(w).height(h).clip_to_bounds(true);
    set_corner(b, WALL_CORNER);
    set_thickness(b, props::padding, pad, pad, pad, pad);
    if (bg) set_handle(b, props::background, *bg);
    b.add_child(content);
    if (idx >= 0) {
        char lb[8], vb[8]; cp_wall_label(idx, lb); cp_wall_value(idx, vb);
        set_str(lbl, props::text, std::string_view(lb, 5));
        set_str(val, props::text, std::string_view(vb, 3));
        set_handle(spot, props::background, sw.chip_bg[(idx / 8) % 8]);
    }
    if (keep) return {std::move(b), std::move(lbl), std::move(val), std::move(spot)};
    return {std::move(b), TextBlock{}, TextBlock{}, Border{}};
}

void bind_tile(const Swatches& sw, const TileHandles& th, std::int32_t idx, const SolidColorBrush& bg) {
    char lb[8], vb[8]; cp_wall_label(idx, lb); cp_wall_value(idx, vb);
    set_str(th.label, props::text, std::string_view(lb, 5));
    set_str(th.value, props::text, std::string_view(vb, 3));
    set_handle(th.spot, props::background, sw.chip_bg[(idx / 8) % 8]);
    set_handle(th.border, props::background, bg);
}

// ==================== SCREEN 1: STILL WALL ====================
struct WallScreen {
    Grid root;
    TextBlock clock;
    TranslateTransform cursor_shift;
    int columns = 0, tiles = 0;
    double tw = 0.0, th = 0.0;
    bool use_signals = false;
    std::unique_ptr<SignalTable> sig_tbl;
    std::int64_t slot_clock = -1;
    Signal<double> slot_x, slot_y;

    static WallScreen build(const Swatches& sw, int tier, bool use_signals) {
        WallScreen s;
        s.use_signals = use_signals;
        cp_wall_tier(tier, &s.tw, &s.th);
        s.columns = cp_wall_fit(WALL_WIDTH, s.tw);
        int rows = cp_wall_fit(WALL_HEIGHT, s.th);
        s.tiles = s.columns * rows;

        s.clock = make_text(WALL_CLOCK_TEXT, sw.white, false);
        set_thickness(s.clock, props::margin, 8.0, 0.0, 8.0, 0.0);
        s.clock.vertical_alignment(VerticalAlignment::Center);
        Grid::set_row(s.clock, 1);

        auto wall = Canvas::create();
        wall.clip_to_bounds(true);
        Grid::set_row(wall, 2);
        double pad = s.th * 0.06;
        for (std::int32_t i = 0; i < s.tiles; i++) {
            auto t = make_tile(sw, s.tw, s.th, s.th, pad, &sw.palette[i % 8], i, false);
            Canvas::set_left(t.border, WALL_GAP + static_cast<double>(i % s.columns) * (s.tw + WALL_GAP));
            Canvas::set_top(t.border, WALL_GAP + static_cast<double>(i / s.columns) * (s.th + WALL_GAP));
            wall.add_child(t.border);
        }

        s.cursor_shift = TranslateTransform::create();
        auto cur = Border::create();
        cur.width(s.tw).height(s.th);
        set_corner(cur, WALL_CORNER);
        set_handle(cur, props::border_brush, sw.white);
        set_thickness(cur, props::border_thickness, WALL_CURSOR_WIDTH, WALL_CURSOR_WIDTH, WALL_CURSOR_WIDTH, WALL_CURSOR_WIDTH);
        set_handle(cur, props::render_transform, s.cursor_shift);
        wall.add_child(cur);

        s.root = Grid::create();
        set_handle(s.root, props::background, sw.wall_bg);
        set_str(s.root, EP.row_defs, "56,24,*");
        auto top = make_top_bar(sw, "Still wall");
        s.root.add_child(top);
        s.root.add_child(s.clock);
        s.root.add_child(wall);

        if (use_signals) {
            s.sig_tbl = std::make_unique<SignalTable>(64);
            s.slot_clock = ferro_signal_new(FERRO_SIGNAL_TEXT);
            s.slot_x = s.sig_tbl->create_f64(0.0);
            s.slot_y = s.sig_tbl->create_f64(0.0);
            ferro_signal_bind(s.slot_clock, s.clock.handle(), props::text);
            s.slot_x.bind(s.cursor_shift, props::x);
            s.slot_y.bind(s.cursor_shift, props::y);
        }
        s.on_frame(0);
        return s;
    }

    void on_frame(std::int32_t frame) {
        char clk[24];
        int n = std::snprintf(clk, sizeof clk, "frame %06d", frame);
        std::int32_t ci = cp_wall_cursor(frame, tiles);
        double cx = WALL_GAP + static_cast<double>(ci % columns) * (tw + WALL_GAP);
        double cy = WALL_GAP + static_cast<double>(ci / columns) * (th + WALL_GAP);
        if (use_signals) {
            check_rc(ferro_signal_set_str(slot_clock, clk, n));
            slot_x.set(cx);
            slot_y.set(cy);
            sig_tbl->apply();
        } else {
            set_str(clock, props::text, std::string_view(clk, static_cast<std::size_t>(n)));
            cursor_shift.x(cx).y(cy);
        }
    }
};

// ==================== SCREEN 2: GAUNTLET ====================
struct TickerH {
    CpTicker q{};
    TextBlock price, change;
    Object bar_obj;
    std::unique_ptr<BarInst> bar;
    bool was_up = true;
};
struct CardH {
    Image avatar;
    TextBlock title, subtitle, body, percent;
    Object prog_obj, spark_obj;
    std::unique_ptr<BarInst> prog;
    std::unique_ptr<SparkInst> spark;
    Border chip_b[3];
    TextBlock chip_t[3];
    TextBlock stat[3];
    Border badge;
    RotateTransform badge_tilt;
    bool badge_visible = true;
    int card_idx = 0;
};
struct CardRowH { Grid root; std::vector<CardH> cards; };
struct ClusterChipH { Border border; TextBlock text; int rem = 0, col = 0; };
struct ClusterRowH { Border root; std::vector<ClusterChipH> chips; };
struct LayerH {
    int layer = 0;
    RotateTransform tilt, nested_tilt;
    TranslateTransform shift;
    Signal<double> slot_tilt, slot_x, slot_y, slot_nested;
};

std::string make_cols_def(int cols, double gap) {
    std::string out;
    char gb[32];
    int gn = std::snprintf(gb, sizeof gb, "%.4g", gap);
    for (int i = 0; i < cols; i++) {
        if (i > 0) { out.push_back(','); out.append(gb, static_cast<std::size_t>(gn)); out.push_back(','); }
        out.push_back('*');
    }
    return out;
}

struct GauntletScreen {
    Grid root, content;
    TranslateTransform list_shift;
    CpGauntletTier tier{};
    CustomClasses cls{};
    std::vector<CpPost> posts;
    std::vector<Bitmap> avatars;
    std::int64_t spark_fills[8]{}, spark_pens[8]{};
    std::vector<TickerH> tickers;
    std::vector<CardRowH> card_rows;
    std::vector<ClusterRowH> cluster_rows;
    std::vector<LayerH> layers;
    std::int32_t last_first_row = -1;
    bool use_signals = false;
    std::unique_ptr<SignalTable> sig_tbl;
    Signal<double> slot_w, slot_sy;

    static GauntletScreen build(const Swatches& sw, CustomClasses cls, int tier_idx, double, bool use_signals) {
        GauntletScreen g;
        g.tier = cp_gauntlet_tier(tier_idx);
        g.cls = cls;
        g.use_signals = use_signals;
        CpPost* raw_p = cp_make_posts();
        g.posts.assign(raw_p, raw_p + POST_COUNT);
        std::free(raw_p);

        if (use_signals) g.sig_tbl = std::make_unique<SignalTable>(256);

        double s = g.tier.scale;
        std::vector<std::uint8_t> rgba(AVATAR_SIZE * AVATAR_SIZE * 4);
        for (int i = 0; i < AVATAR_COUNT; i++) {
            cp_avatar_rgba(i, rgba.data());
            g.avatars.push_back(Bitmap::from_pixels(AVATAR_SIZE, AVATAR_SIZE, rgba.data(), rgba.size(),
                                                    AVATAR_SIZE * 4, FERRO_PIXEL_RGBA8888, FERRO_ALPHA_OPAQUE));
            std::int64_t base = PALETTE_ARGB[i];
            g.spark_fills[i] = ferro_draw_brush((base & 0x00FFFFFFLL) | (0x38LL << 24));
            g.spark_pens[i] = ferro_draw_pen(base, 1.5 * s);
        }

        auto ticker_panel = WrapPanel::create();
        ticker_panel.item_spacing(4.0 * s).line_spacing(4.0 * s);
        set_thickness(ticker_panel, props::margin, 8.0 * s, 8.0 * s, 8.0 * s, 8.0 * s);
        CpTicker* raw_t = cp_make_tickers(g.tier.tickers);
        g.tickers.reserve(static_cast<std::size_t>(g.tier.tickers));
        for (int i = 0; i < g.tier.tickers; i++) {
            TickerH th;
            th.q = raw_t[i];
            auto sym = make_text(10.0 * s, sw.ink, true);
            sym.text(th.q.symbol).vertical_alignment(VerticalAlignment::Center);
            th.price = make_text(10.0 * s, sw.body, false);
            th.price.vertical_alignment(VerticalAlignment::Center);
            th.change = make_text(10.0 * s, sw.up, false);
            th.change.vertical_alignment(VerticalAlignment::Center);
            th.bar_obj = Object(detail::Adopt{}, ferro_create(cls.bar_cls));
            check_rc(ferro_set_f64(th.bar_obj.handle(), props::width, 20.0 * s));
            check_rc(ferro_set_f64(th.bar_obj.handle(), props::height, 4.0 * s));
            check_rc(ferro_set_i64(th.bar_obj.handle(), props::vertical_alignment, static_cast<std::int64_t>(VerticalAlignment::Center)));
            th.bar = std::make_unique<BarInst>();
            th.bar->kind = 0; th.bar->radius = 2.0 * s;
            th.bar->track_brush = sw.draw_hairline; th.bar->fill_brush = sw.draw_palette[i % 8];
            th.bar->base_cents = th.q.base_cents; th.bar->swing_cents = th.q.swing_cents;
            th.bar->step = th.q.step; th.bar->phase = th.q.phase;
            check_rc(ferro_object_set_data(th.bar_obj.handle(), th.bar.get(), nullptr));
            auto row = StackPanel::create();
            row.orientation(Orientation::Horizontal).spacing(4.0 * s);
            row.add_child(sym); row.add_child(th.price); row.add_child(th.change); row.add_child(th.bar_obj);
            auto b = Border::create();
            set_handle(b, props::background, sw.white);
            set_corner(b, 6.0 * s);
            set_thickness(b, props::padding, 6.0 * s, 3.0 * s, 6.0 * s, 3.0 * s);
            b.add_child(row);
            ticker_panel.add_child(b);
            g.tickers.push_back(std::move(th));
        }
        std::free(raw_t);

        int sets = s <= 0.16 ? 3 : (s <= 0.45 ? 2 : 1);
        auto list_stack = StackPanel::create();
        g.list_shift = TranslateTransform::create();
        set_handle(list_stack, props::render_transform, g.list_shift);
        std::string cols_def = make_cols_def(g.tier.columns, 8.0 * s);
        std::string cl_cols = make_cols_def(3, 2.0 * s);
        char shadow[64];
        int shn = std::snprintf(shadow, sizeof shadow, "0 %.4g %.4g 0 #3D000000", s, 3.0 * s);
        std::string_view shadow_sv(shadow, static_cast<std::size_t>(shn));
        static constexpr const char* FLBL[3] = {"likes", "replies", "shares"};

        for (int st = 0; st < sets; st++) {
            for (int r = 0; r < 5; r++) {
                CardRowH cr;
                cr.root = Grid::create();
                set_thickness(cr.root, props::margin, 8.0 * s, 0.0, 8.0 * s, 8.0 * s);
                set_str(cr.root, EP.col_defs, cols_def);
                cr.cards.reserve(static_cast<std::size_t>(g.tier.columns));
                for (int c = 0; c < g.tier.columns; c++) {
                    CardH cv;
                    cv.avatar = Image::create();
                    cv.avatar.width(32.0 * s).height(32.0 * s).stretch(Stretch::UniformToFill);
                    auto avc = Border::create();
                    set_corner(avc, 16.0 * s);
                    avc.clip_to_bounds(true).vertical_alignment(VerticalAlignment::Center);
                    set_thickness(avc, props::margin, 0, 0, 8.0 * s, 0);
                    avc.add_child(cv.avatar);
                    cv.title = make_paragraph(13.0 * s, sw.ink, 2, true);
                    cv.subtitle = make_text(11.0 * s, sw.muted, false);
                    check_rc(ferro_set_i64(cv.subtitle.handle(), props::max_lines, 1));
                    set_str(cv.subtitle, props::text_trimming, "CharacterEllipsis");
                    auto ht = StackPanel::create();
                    ht.vertical_alignment(VerticalAlignment::Center);
                    ht.add_child(cv.title); ht.add_child(cv.subtitle);
                    Grid::set_column(ht, 1);
                    auto hdr = Grid::create();
                    set_str(hdr, EP.col_defs, "Auto,*");
                    hdr.add_child(avc); hdr.add_child(ht);
                    cv.body = make_paragraph(12.0 * s, sw.body, 4, false);
                    cv.prog_obj = Object(detail::Adopt{}, ferro_create(cls.bar_cls));
                    check_rc(ferro_set_f64(cv.prog_obj.handle(), props::height, 6.0 * s));
                    check_rc(ferro_set_i64(cv.prog_obj.handle(), props::vertical_alignment, static_cast<std::int64_t>(VerticalAlignment::Center)));
                    cv.prog = std::make_unique<BarInst>();
                    cv.prog->kind = 1; cv.prog->radius = 3.0 * s;
                    cv.prog->track_brush = sw.draw_hairline; cv.prog->fill_brush = sw.draw_palette[0];
                    check_rc(ferro_object_set_data(cv.prog_obj.handle(), cv.prog.get(), nullptr));
                    cv.percent = make_text(10.0 * s, sw.muted, false);
                    cv.percent.vertical_alignment(VerticalAlignment::Center);
                    set_thickness(cv.percent, props::margin, 6.0 * s, 0, 0, 0);
                    Grid::set_column(cv.percent, 1);
                    auto prow = Grid::create();
                    set_str(prow, EP.col_defs, "*,Auto");
                    prow.add_child(cv.prog_obj); prow.add_child(cv.percent);
                    cv.spark_obj = Object(detail::Adopt{}, ferro_create(cls.spark_cls));
                    check_rc(ferro_set_f64(cv.spark_obj.handle(), props::height, 36.0 * s));
                    cv.spark = std::make_unique<SparkInst>();
                    cv.spark->fill_brush = g.spark_fills[0]; cv.spark->line_pen = g.spark_pens[0];
                    check_rc(ferro_object_set_data(cv.spark_obj.handle(), cv.spark.get(), nullptr));
                    auto cflow = WrapPanel::create();
                    cflow.item_spacing(4.0 * s).line_spacing(4.0 * s);
                    for (int k = 0; k < 3; k++) {
                        cv.chip_t[k] = make_text(10.0 * s, sw.ink, false);
                        cv.chip_b[k] = Border::create();
                        set_corner(cv.chip_b[k], 10.0 * s);
                        set_thickness(cv.chip_b[k], props::padding, 8.0 * s, 3.0 * s, 8.0 * s, 3.0 * s);
                        cv.chip_b[k].add_child(cv.chip_t[k]);
                        cflow.add_child(cv.chip_b[k]);
                    }
                    auto footer = Grid::create();
                    set_str(footer, EP.col_defs, "*,1,*,1,*");
                    for (int k = 0; k < 3; k++) {
                        if (k > 0) {
                            auto div = Border::create();
                            set_handle(div, props::background, sw.hairline);
                            Grid::set_column(div, k * 2 - 1);
                            footer.add_child(div);
                        }
                        cv.stat[k] = make_text(12.0 * s, sw.ink, true);
                        cv.stat[k].horizontal_alignment(HorizontalAlignment::Center);
                        auto fl = make_text(9.0 * s, sw.muted, false);
                        fl.text(FLBL[k]).horizontal_alignment(HorizontalAlignment::Center);
                        auto ctr = StackPanel::create();
                        ctr.add_child(cv.stat[k]); ctr.add_child(fl);
                        Grid::set_column(ctr, k * 2);
                        footer.add_child(ctr);
                    }
                    auto col = StackPanel::create();
                    col.spacing(6.0 * s);
                    col.add_child(hdr); col.add_child(cv.body); col.add_child(prow);
                    col.add_child(cv.spark_obj); col.add_child(cflow); col.add_child(footer);
                    auto fbox = Border::create();
                    set_handle(fbox, props::background, sw.white);
                    set_handle(fbox, props::border_brush, sw.hairline);
                    set_thickness(fbox, props::border_thickness, 1, 1, 1, 1);
                    set_corner(fbox, 12.0 * s);
                    double pi = 10.0 * s - 1.0 > 0.0 ? 10.0 * s - 1.0 : 0.0;
                    set_thickness(fbox, props::padding, pi, pi, pi, pi);
                    fbox.box_shadow(shadow_sv);
                    fbox.add_child(col);
                    auto hot = make_text(9.0 * s, sw.white, true); hot.text("HOT");
                    cv.badge = Border::create();
                    set_handle(cv.badge, props::background, sw.palette[0]);
                    set_corner(cv.badge, 8.0 * s);
                    set_thickness(cv.badge, props::padding, 6.0 * s, 2.0 * s, 6.0 * s, 2.0 * s);
                    cv.badge.horizontal_alignment(HorizontalAlignment::Right).vertical_alignment(VerticalAlignment::Top).opacity(0.9);
                    set_thickness(cv.badge, props::margin, 6.0 * s, 6.0 * s, 6.0 * s, 6.0 * s);
                    cv.badge_tilt = RotateTransform::create();
                    set_handle(cv.badge, props::render_transform, cv.badge_tilt);
                    cv.badge.add_child(hot);
                    auto cp = Panel::create();
                    cp.vertical_alignment(VerticalAlignment::Top);
                    cp.add_child(fbox); cp.add_child(cv.badge);
                    Grid::set_column(cp, c * 2);
                    cr.root.add_child(cp);
                    cr.cards.push_back(std::move(cv));
                }
                list_stack.add_child(cr.root);
                g.card_rows.push_back(std::move(cr));
            }
            ClusterRowH cl;
            Border inner;
            for (int rem = 0; rem <= g.tier.depth; rem++) {
                auto row = Grid::create(); set_str(row, EP.col_defs, cl_cols);
                for (int c = 0; c < 3; c++) {
                    auto txt = make_text(9.0 * s, sw.white, false);
                    check_rc(ferro_set_i64(txt.handle(), props::text_wrapping, static_cast<std::int64_t>(TextWrapping::Wrap)));
                    auto b = Border::create(); set_corner(b, 2.0 * s);
                    b.vertical_alignment(VerticalAlignment::Top);
                    Grid::set_column(b, c * 2);
                    b.add_child(txt); row.add_child(b);
                    cl.chips.push_back({std::move(b), std::move(txt), rem, c});
                }
                auto stack = StackPanel::create(); stack.spacing(s);
                stack.add_child(row);
                if (inner.handle()) stack.add_child(inner);
                auto view = Border::create();
                set_handle(view, props::background, sw.level_bg[rem % 2]);
                set_corner(view, 4.0 * s);
                set_thickness(view, props::padding, 3.0 * s, s, s, s);
                view.add_child(stack);
                inner = std::move(view);
            }
            set_thickness(inner, props::margin, 8.0 * s, 0.0, 8.0 * s, 8.0 * s);
            cl.root = std::move(inner);
            list_stack.add_child(cl.root);
            g.cluster_rows.push_back(std::move(cl));
        }

        auto viewport = Border::create();
        viewport.clip_to_bounds(true);
        viewport.add_child(list_stack);

        auto area = Grid::create();
        area.clip_to_bounds(true);
        Grid::set_row(area, 1);
        area.add_child(viewport);

        for (int l = 0; l < g.tier.layers; l++) {
            LayerH lh; lh.layer = l;
            char lbuf[48];
            auto title = make_text(13.0, sw.white, true);
            std::snprintf(lbuf, sizeof lbuf, "Stacked layer %d", l + 1);
            title.text(lbuf);
            auto cells = StackPanel::create(); cells.spacing(3.0);
            for (int r = 0; r < g.tier.layer_rows; r++) {
                auto line = StackPanel::create();
                line.orientation(Orientation::Horizontal).spacing(3.0);
                for (int c = 0; c < LAYER_COLUMNS; c++) {
                    int cell = r * LAYER_COLUMNS + c;
                    auto lbl = make_text(9.0, sw.white, false);
                    std::snprintf(lbuf, sizeof lbuf, "%d", cell + 1);
                    lbl.text(lbuf).horizontal_alignment(HorizontalAlignment::Center).vertical_alignment(VerticalAlignment::Center);
                    auto bc = Border::create();
                    set_handle(bc, props::background, sw.palette[cp_layer_cell_color(l, cell)]);
                    set_corner(bc, 4.0); bc.width(22.0).height(22.0);
                    bc.add_child(lbl); line.add_child(bc);
                }
                cells.add_child(line);
            }
            auto hd = make_text(11.0, sw.ink, true);
            std::snprintf(lbuf, sizeof lbuf, "Nested in layer %d", l + 1); hd.text(lbuf);
            auto nb = make_text(11.0, sw.body, false); nb.text("Tilts against its panel");
            auto nl = StackPanel::create(); nl.spacing(2.0);
            nl.add_child(hd); nl.add_child(nb);
            auto nested = Border::create();
            set_handle(nested, props::background, sw.nested_bg); set_corner(nested, 8.0);
            set_thickness(nested, props::padding, 8, 6, 8, 6);
            lh.nested_tilt = RotateTransform::create();
            set_handle(nested, props::render_transform, lh.nested_tilt);
            nested.add_child(nl);
            auto body = StackPanel::create(); body.spacing(8.0);
            body.add_child(title); body.add_child(cells); body.add_child(nested);
            auto panel = Border::create();
            set_handle(panel, props::background, sw.layer_bg); set_corner(panel, 12.0);
            set_thickness(panel, props::padding, 10, 10, 10, 10);
            panel.box_shadow("0 6 18 0 #59000000");
            lh.tilt = RotateTransform::create();
            set_handle(panel, props::render_transform, lh.tilt);
            panel.add_child(body);
            auto outer = Border::create();
            outer.horizontal_alignment(HorizontalAlignment::Left).vertical_alignment(VerticalAlignment::Top);
            lh.shift = TranslateTransform::create();
            set_handle(outer, props::render_transform, lh.shift);
            outer.add_child(panel);
            area.add_child(outer);
            if (use_signals) {
                lh.slot_tilt = g.sig_tbl->create_f64(0.0);
                lh.slot_x = g.sig_tbl->create_f64(0.0);
                lh.slot_y = g.sig_tbl->create_f64(0.0);
                lh.slot_nested = g.sig_tbl->create_f64(0.0);
                lh.slot_tilt.bind(lh.tilt, props::angle);
                lh.slot_x.bind(lh.shift, props::x);
                lh.slot_y.bind(lh.shift, props::y);
                lh.slot_nested.bind(lh.nested_tilt, props::angle);
            }
            g.layers.push_back(std::move(lh));
        }

        g.content = Grid::create();
        set_str(g.content, EP.row_defs, "Auto,*");
        g.content.horizontal_alignment(HorizontalAlignment::Left);
        Grid::set_row(g.content, 1);
        g.content.add_child(ticker_panel);
        g.content.add_child(area);

        g.root = Grid::create();
        set_handle(g.root, props::background, sw.surface);
        set_str(g.root, EP.row_defs, "56,*");
        auto top = make_top_bar(sw, "Gauntlet");
        g.root.add_child(top);
        g.root.add_child(g.content);

        if (use_signals) {
            g.slot_w = g.sig_tbl->create_f64(WIN_WIDTH);
            g.slot_sy = g.sig_tbl->create_f64(0.0);
            g.slot_w.bind(g.content, props::width);
            g.slot_sy.bind(g.list_shift, props::y);
        }
        g.on_frame(sw, 0);
        return g;
    }

    void rebind(const Swatches& sw, std::int32_t first_row) {
        char buf[64];
        int card_sets = static_cast<int>(cluster_rows.size());
        int card_idx = 0;
        for (int st = 0; st < card_sets; st++) {
            std::int32_t base = first_row + st * 6;
            for (int r = 0; r < 5; r++) {
                auto& cr = card_rows[static_cast<std::size_t>(card_idx++)];
                std::int32_t row_id = base + r;
                std::int32_t pbase = row_id * tier.columns;
                for (int c = 0; c < tier.columns; c++) {
                    auto& cv = cr.cards[static_cast<std::size_t>(c)];
                    std::int32_t pi = (pbase + c) % POST_COUNT;
                    const CpPost& p = posts[static_cast<std::size_t>(pi)];
                    cv.card_idx = pi;
                    set_handle(cv.avatar, props::source, avatars[static_cast<std::size_t>(p.color % AVATAR_COUNT)]);
                    cv.title.text(p.title);
                    cv.subtitle.text(p.subtitle);
                    cv.body.text(p.body);
                    cv.prog->card = pi;
                    cv.prog->fill_brush = sw.draw_palette[p.color % 8];
                    cv.spark->card = pi;
                    cv.spark->fill_brush = spark_fills[p.color % 8];
                    cv.spark->line_pen = spark_pens[p.color % 8];
                    cv.chip_t[0].text(p.tag0); set_handle(cv.chip_b[0], props::background, sw.chip_bg[p.tag0_color % 8]);
                    cv.chip_t[1].text(p.tag1); set_handle(cv.chip_b[1], props::background, sw.chip_bg[p.tag1_color % 8]);
                    cv.chip_t[2].text(p.tag2); set_handle(cv.chip_b[2], props::background, sw.chip_bg[p.tag2_color % 8]);
                    cv.stat[0].text(p.stat0); cv.stat[1].text(p.stat1); cv.stat[2].text(p.stat2);
                    bool vis = (pi % 3) == 0;
                    if (vis != cv.badge_visible) {
                        cv.badge_visible = vis;
                        cv.badge.is_visible(vis);
                    }
                }
            }
            std::int32_t cl_id = base / 6;
            for (auto& ch : cluster_rows[static_cast<std::size_t>(st)].chips) {
                set_handle(ch.border, props::background, sw.palette[(cl_id + ch.rem + ch.col) % 8]);
                int n = std::snprintf(buf, sizeof buf, "d%d.%d.%d", cl_id, ch.rem, ch.col);
                set_str(ch.text, props::text, std::string_view(buf, static_cast<std::size_t>(n)));
            }
        }
    }

    void on_frame(const Swatches& sw, std::int32_t frame) {
        char buf[64];
        double cw = WIN_WIDTH * cp_width_fraction(frame);
        double total_scroll = static_cast<double>(frame) * GAUNTLET_SCROLL_PER_FRAME;
        double row_h = 260.0 * tier.scale;
        if (row_h < 24.0) row_h = 24.0;
        std::int32_t first_row = static_cast<std::int32_t>(total_scroll / row_h);
        double sub_y = -(total_scroll - static_cast<double>(first_row) * row_h);

        if (use_signals) {
            slot_w.set(cw); slot_sy.set(sub_y);
        } else {
            content.width(cw); list_shift.y(sub_y);
        }

        if (first_row != last_first_row) {
            last_first_row = first_row;
            rebind(sw, first_row);
        }

        for (auto& th : tickers) {
            std::int32_t cents = cp_ticker_cents(&th.q, frame);
            int n1 = cp_fmt_cents(cents, buf, sizeof buf);
            set_str(th.price, props::text, std::string_view(buf, static_cast<std::size_t>(n1)));
            int n2 = cp_fmt_change(th.q.base_cents, cents, buf, sizeof buf);
            set_str(th.change, props::text, std::string_view(buf, static_cast<std::size_t>(n2)));
            bool is_up = cents >= th.q.base_cents;
            if (is_up != th.was_up) {
                th.was_up = is_up;
                set_handle(th.change, props::foreground, is_up ? sw.up : sw.down);
            }
            th.bar->frame = frame;
            check_rc(ferro_set_i64(th.bar_obj.handle(), cls.bar_frame_prop, frame));
        }

        for (auto& cr : card_rows) {
            for (auto& cv : cr.cards) {
                std::int32_t pm = cp_progress_permille(cv.card_idx, frame);
                int pn = std::snprintf(buf, sizeof buf, "%d%%", pm / 10);
                set_str(cv.percent, props::text, std::string_view(buf, static_cast<std::size_t>(pn)));
                cv.prog->frame = frame;
                check_rc(ferro_set_i64(cv.prog_obj.handle(), cls.bar_frame_prop, frame));
                cv.spark->frame = frame;
                check_rc(ferro_set_i64(cv.spark_obj.handle(), cls.spark_frame_prop, frame));
                if (cv.badge_visible) cv.badge_tilt.angle(cp_badge_degrees(cv.card_idx, frame));
            }
        }

        for (auto& lh : layers) {
            double deg = cp_layer_degrees(lh.layer, frame);
            double lx = cp_layer_x(lh.layer, frame);
            double ly = cp_layer_y(lh.layer, frame);
            if (use_signals) {
                lh.slot_tilt.set(deg); lh.slot_x.set(lx); lh.slot_y.set(ly); lh.slot_nested.set(-deg * 0.6);
            } else {
                lh.tilt.angle(deg); lh.shift.x(lx).y(ly); lh.nested_tilt.angle(-deg * 0.6);
            }
        }
        if (use_signals) sig_tbl->apply();
    }
};

// ==================== SCREEN 3: PATCHWORK + CHAT ====================
struct PatchCardH {
    int id = -1;
    StackPanel root;
    Border header;
    TextBlock title;
    TranslateTransform shift;
    std::vector<TileHandles> tiles;
    bool attached = false;
};
struct ChatSlotH {
    Object root;
    TextBlock text_obj;
    Image gif_obj;
    int kind = 0, last_turn = -1, table_shown = 0;
    std::size_t last_chars = 999999;
    std::vector<Border> table_rows;
};

Canvas make_patch_box(double pw, double ph) {
    auto c = Canvas::create();
    c.width(pw).height(ph).clip_to_bounds(true);
    return c;
}

Border make_scroll_row_batched(FrameEncoder& enc, CpPatchTiles pt, int row) {
    enc.reset();
    double pad = pt.height * 0.06, dot = pt.height * 0.22;
    char pad_s[32], cor_s[32], mar_s[48], dr_s[32];
    int pad_n = std::snprintf(pad_s, sizeof pad_s, "%.4g", pad);
    int cor_n = std::snprintf(cor_s, sizeof cor_s, "%.4g", WALL_CORNER);
    int mar_n = std::snprintf(mar_s, sizeof mar_s, "%.4g,0,0,%.4g", PW_GAP, PW_GAP);
    int dr_n = std::snprintf(dr_s, sizeof dr_s, "%.4g", dot * 0.5);
    std::string_view pad_sv(pad_s, static_cast<std::size_t>(pad_n));
    std::string_view cor_sv(cor_s, static_cast<std::size_t>(cor_n));
    std::string_view mar_sv(mar_s, static_cast<std::size_t>(mar_n));
    std::string_view dr_sv(dr_s, static_cast<std::size_t>(dr_n));

    enc.open(types::StackPanel, 0)
       .i64(props::orientation, static_cast<std::int64_t>(Orientation::Horizontal))
       .f64(props::spacing, PW_GAP)
       .str(props::margin, mar_sv);
    for (int c = 0; c < pt.columns; c++) {
        int idx = row * pt.columns + c;
        char lb[8], vb[8]; cp_wall_label(idx, lb); cp_wall_value(idx, vb);
        enc.open(types::Border, 0)
           .f64(props::width, pt.width).f64(props::height, pt.height)
           .str(props::corner_radius, cor_sv).str(props::padding, pad_sv)
           .bool_(props::clip_to_bounds, true).str(props::background, PALETTE_HEX[idx % 8])
           .open(types::StackPanel, 0)
             .open(types::TextBlock, 0)
               .f64(props::font_size, pt.height * 0.30).str(props::foreground, "#FFFFFFFF")
               .str(props::font_weight, "Bold").str(props::text, std::string_view(lb, 5))
             .close()
             .open(types::StackPanel, 0)
               .i64(props::orientation, static_cast<std::int64_t>(Orientation::Horizontal))
               .f64(props::spacing, dot * 0.5)
               .open(types::Border, 0)
                 .f64(props::width, dot).f64(props::height, dot)
                 .str(props::corner_radius, dr_sv)
                 .i64(props::vertical_alignment, static_cast<std::int64_t>(VerticalAlignment::Center))
                 .str(props::background, CHIP_BG_HEX[(idx / 8) % 8])
               .close()
               .open(types::TextBlock, 0)
                 .f64(props::font_size, pt.height * 0.26).str(props::foreground, "#FFFFFFFF")
                 .str(props::text, std::string_view(vb, 3))
               .close()
             .close()
           .close()
         .close();
    }
    enc.close();
    auto host = Border::create();
    enc.commit(host);
    return host;
}

void bind_chat_slot(ChatSlotH& slot, int block_idx, int shown) {
    if (slot.kind == CHAT_KIND_HEADING || slot.kind == CHAT_KIND_PARAGRAPH || slot.kind == CHAT_KIND_CODE) {
        const char* full = cp_chat_block_text(block_idx % CHAT_TURN_LEN);
        std::size_t flen = std::strlen(full);
        std::size_t now = static_cast<std::size_t>(shown) >= flen ? flen
            : (static_cast<std::size_t>(shown) * CHAT_TOKEN_CHARS > flen ? flen : static_cast<std::size_t>(shown) * CHAT_TOKEN_CHARS);
        int turn = block_idx / CHAT_TURN_LEN;
        if (slot.last_turn == turn && slot.last_chars == now) return;
        slot.last_turn = turn; slot.last_chars = now;
        char buf[1024];
        int p = slot.kind == CHAT_KIND_CODE
            ? std::snprintf(buf, sizeof buf, "// #%05d\n", turn % 100000)
            : std::snprintf(buf, sizeof buf, "#%05d ", turn % 100000);
        if (static_cast<std::size_t>(p) + now >= sizeof buf) now = sizeof buf - 1 - static_cast<std::size_t>(p);
        std::memcpy(buf + p, full, now);
        set_str(slot.text_obj, props::text, std::string_view(buf, static_cast<std::size_t>(p) + now));
    } else if (slot.kind == CHAT_KIND_TABLE) {
        int count = shown < 0 ? 0 : (shown > 6 ? 6 : shown);
        while (slot.table_shown > count) check_rc(ferro_remove_child(slot.root.handle(), slot.table_rows[static_cast<std::size_t>(--slot.table_shown)].handle()));
        while (slot.table_shown < count) check_rc(ferro_add_child(slot.root.handle(), slot.table_rows[static_cast<std::size_t>(slot.table_shown++)].handle()));
    }
}

struct PatchworkScreen {
    Grid root;
    TextBlock clock;
    CpPatchTiles pt{};
    double pw = 0.0, ph = 0.0;
    std::unique_ptr<ChartsInst> charts_data;
    std::vector<Border> recolor_tiles;
    CpInTurn recolor_turn{};
    CpCardsSpec cards_spec{};
    Canvas cards_patch;
    std::vector<PatchCardH> card_pool;
    std::vector<int> card_placed;
    int card_places = 0, card_moves = -1;
    WrapPanel reorder_wrap;
    int reorder_count = 0, reorder_swapped = -1;
    std::vector<TextBlock> deep_numbers;
    CpInTurn deep_turn{};
    StackPanel scroll_stack;
    std::vector<Border> scroll_rows;
    FrameEncoder scroll_enc{16384};
    int scroll_total = 0, scroll_visible = 0, scroll_last_first = 0;
    TextBlock para_text;
    std::string para_buf;
    int para_words = 0, para_changed = 0;
    std::vector<Border> pile_tiles;
    int pile_count = 0, pile_opaque = 0;
    TextBlock chat_status_tb;
    RotateTransform chat_spinner_tilt;
    StackPanel chat_list_stack;
    ScrollViewer chat_scroller;
    ChatSlotH chat_slots[CHAT_TURN_LEN];
    std::vector<Bitmap> chat_gif_bmps;
    int chat_token_count = 0, chat_last_block = -1;
    bool use_signals = false;
    std::unique_ptr<SignalTable> sig_tbl;
    std::int64_t slot_clock = -1;
    Signal<double> slot_spin;

    static PatchworkScreen build(const Swatches& sw, CustomClasses cls, int tier, bool use_signals) {
        PatchworkScreen s;
        s.use_signals = use_signals;
        if (use_signals) s.sig_tbl = std::make_unique<SignalTable>(64);
        double tw, th; cp_wall_tier(tier, &tw, &th);
        double area_h = WIN_HEIGHT - 56.0 - WALL_CLOCK_HEIGHT;
        s.pw = std::floor((WIN_WIDTH - CHAT_WIDTH) / PW_PATCH_COLUMNS);
        s.ph = std::floor(area_h / PW_PATCH_ROWS);
        s.pt = cp_pw_tiles(tw, th, s.pw, s.ph);
        double pad = s.pt.height * 0.06;
        int pt_count = s.pt.columns * s.pt.rows;

        s.clock = make_text(WALL_CLOCK_TEXT, sw.white, false);
        set_thickness(s.clock, props::margin, 8, 0, 8, 0);
        s.clock.vertical_alignment(VerticalAlignment::Center);
        Grid::set_row(s.clock, 1);
        auto patches = Canvas::create();

        // 0. Still
        auto p0 = make_patch_box(s.pw, s.ph);
        for (int i = 0; i < pt_count; i++) {
            auto t = make_tile(sw, s.pt.width, s.pt.height, s.pt.height, pad, &sw.palette[i % 8], i, false);
            Canvas::set_left(t.border, PW_GAP + static_cast<double>(i % s.pt.columns) * (s.pt.width + PW_GAP));
            Canvas::set_top(t.border, PW_GAP + static_cast<double>(i / s.pt.columns) * (s.pt.height + PW_GAP));
            p0.add_child(t.border);
        }
        Canvas::set_left(p0, 0); Canvas::set_top(p0, 0); patches.add_child(p0);

        // 1. Charts
        auto p1 = make_patch_box(s.pw, s.ph);
        int chc = s.pt.columns / 2 < 1 ? 1 : s.pt.columns / 2;
        int chr = s.pt.rows / 2 < 1 ? 1 : s.pt.rows / 2;
        double chw = 2.0 * s.pt.width + PW_GAP, chh = 2.0 * s.pt.height + PW_GAP;
        double step = chw / static_cast<double>(PW_CHART_POINTS - 1);
        s.charts_data = std::make_unique<ChartsInst>();
        for (int i = 0; i < chc * chr; i++) {
            double ox = PW_GAP + static_cast<double>(i % chc) * (chw + PW_GAP);
            double oy = PW_GAP + static_cast<double>(i / chc) * (chh + PW_GAP);
            std::int64_t pb = ferro_path_begin(FERRO_FILL_NONZERO);
            for (int pt = 0; pt < PW_CHART_POINTS; pt++) {
                double px = ox + static_cast<double>(pt) * step, py = oy + chh * (1.0 - cp_chart_value(i, pt));
                if (pt == 0) ferro_path_figure(pb, px, py, false);
                else ferro_path_line_to(pb, px, py);
            }
            ferro_path_end_figure(pb, false);
            s.charts_data->geoms.push_back(ferro_path_finish(pb));
            s.charts_data->pens.push_back(sw.draw_chart_pens[i % 8]);
        }
        Object ch_obj(detail::Adopt{}, ferro_create(cls.charts_cls));
        check_rc(ferro_set_f64(ch_obj.handle(), props::width, s.pw));
        check_rc(ferro_set_f64(ch_obj.handle(), props::height, s.ph));
        check_rc(ferro_object_set_data(ch_obj.handle(), s.charts_data.get(), nullptr));
        p1.add_child(ch_obj);
        Canvas::set_left(p1, s.pw); Canvas::set_top(p1, 0); patches.add_child(p1);

        // 2. Recolor
        auto p2 = make_patch_box(s.pw, s.ph);
        s.recolor_turn = {s.pt.columns, s.pt.rows};
        s.recolor_tiles.reserve(static_cast<std::size_t>(pt_count));
        for (int i = 0; i < pt_count; i++) {
            int c = (i + cp_inturn_step(s.recolor_turn, i, 0)) % 8;
            auto t = make_tile(sw, s.pt.width, s.pt.height, s.pt.height, pad, &sw.palette[c], i, false);
            Canvas::set_left(t.border, PW_GAP + static_cast<double>(i % s.pt.columns) * (s.pt.width + PW_GAP));
            Canvas::set_top(t.border, PW_GAP + static_cast<double>(i / s.pt.columns) * (s.pt.height + PW_GAP));
            p2.add_child(t.border);
            s.recolor_tiles.push_back(std::move(t.border));
        }
        Canvas::set_left(p2, s.pw * 2.0); Canvas::set_top(p2, 0); patches.add_child(p2);

        // 3. Cards
        s.cards_patch = make_patch_box(s.pw, s.ph);
        s.cards_spec = cp_cards_spec(s.pt.columns, s.pt.rows, s.pt.height, s.ph);
        s.card_places = s.cards_spec.slots + 1;
        s.card_placed.assign(static_cast<std::size_t>(s.card_places), -1);
        for (int i = 0; i < s.card_places; i++) {
            PatchCardH pc;
            pc.title = make_text(s.pt.height * 0.30, sw.white, true);
            pc.header = Border::create();
            pc.header.width(cp_reorder_width(s.cards_spec.columns, s.pt.width)).height(s.pt.height).clip_to_bounds(true);
            set_corner(pc.header, WALL_CORNER);
            set_thickness(pc.header, props::padding, pad, pad, pad, pad);
            pc.header.add_child(pc.title);
            pc.root = StackPanel::create(); pc.root.spacing(PW_GAP);
            set_thickness(pc.root, props::margin, PW_GAP, 0, PW_GAP, 0);
            pc.shift = TranslateTransform::create();
            set_handle(pc.root, props::render_transform, pc.shift);
            pc.root.add_child(pc.header);
            for (int r = 0; r < s.cards_spec.rows; r++) {
                auto line = StackPanel::create();
                line.orientation(Orientation::Horizontal).spacing(PW_GAP);
                for (int c = 0; c < s.cards_spec.columns; c++) {
                    auto th = make_tile(sw, s.pt.width, s.pt.height, s.pt.height, pad, nullptr, -1, true);
                    line.add_child(th.border);
                    pc.tiles.push_back(std::move(th));
                }
                pc.root.add_child(line);
            }
            s.card_pool.push_back(std::move(pc));
        }
        Canvas::set_left(s.cards_patch, 0); Canvas::set_top(s.cards_patch, s.ph); patches.add_child(s.cards_patch);

        // 4. Reorder
        auto p4 = make_patch_box(s.pw, s.ph);
        s.reorder_count = cp_reorder_count(pt_count);
        s.reorder_wrap = WrapPanel::create();
        s.reorder_wrap.item_spacing(PW_GAP).line_spacing(PW_GAP);
        for (int i = 0; i < s.reorder_count; i++) {
            auto t = make_tile(sw, cp_reorder_width(cp_reorder_units(i), s.pt.width), s.pt.height, s.pt.height, pad, &sw.palette[i % 8], i, false);
            s.reorder_wrap.add_child(t.border);
        }
        auto rf = Border::create(); rf.width(s.pw).height(s.ph);
        set_thickness(rf, props::padding, PW_GAP, PW_GAP, PW_GAP, PW_GAP);
        rf.add_child(s.reorder_wrap); p4.add_child(rf);
        Canvas::set_left(p4, s.pw); Canvas::set_top(p4, s.ph); patches.add_child(p4);

        // 5. Deep
        auto p5 = make_patch_box(s.pw, s.ph);
        s.deep_turn = {chc, chr};
        for (int i = 0; i < chc * chr; i++) {
            auto num = make_text(s.pt.height * 0.30, sw.white, true);
            char db[8]; int dn = std::snprintf(db, sizeof db, "%03d", (i * 7 + cp_inturn_step(s.deep_turn, i, 0)) % 1000);
            set_str(num, props::text, std::string_view(db, static_cast<std::size_t>(dn)));
            Object inner = num;
            for (int lv = PW_DEPTH - 1; lv >= 0; lv--) {
                auto nest = Border::create();
                set_handle(nest, props::background, sw.palette[(i + lv) % 8]);
                set_thickness(nest, props::padding, pad, pad, pad, pad);
                nest.add_child(inner);
                inner = std::move(nest);
            }
            check_rc(ferro_set_f64(inner.handle(), props::width, chw));
            check_rc(ferro_set_f64(inner.handle(), props::height, chh));
            Canvas::set_left(inner, PW_GAP + static_cast<double>(i % chc) * (chw + PW_GAP));
            Canvas::set_top(inner, PW_GAP + static_cast<double>(i / chc) * (chh + PW_GAP));
            p5.add_child(inner);
            s.deep_numbers.push_back(std::move(num));
        }
        Canvas::set_left(p5, s.pw * 2.0); Canvas::set_top(p5, s.ph); patches.add_child(p5);

        // 6. Scroll
        auto p6 = make_patch_box(s.pw, s.ph);
        s.scroll_total = cp_scroll_rows(s.pt.columns); s.scroll_visible = s.pt.rows;
        s.scroll_stack = StackPanel::create();
        set_thickness(s.scroll_stack, props::margin, 0, PW_GAP, 0, 0);
        for (int r = 0; r < s.scroll_visible; r++) {
            auto row_h = make_scroll_row_batched(s.scroll_enc, s.pt, r);
            s.scroll_stack.add_child(row_h);
            s.scroll_rows.push_back(std::move(row_h));
        }
        p6.add_child(s.scroll_stack);
        Canvas::set_left(p6, 0); Canvas::set_top(p6, s.ph * 2.0); patches.add_child(p6);

        // 7. Paragraph
        auto p7 = make_patch_box(s.pw, s.ph);
        s.para_words = pt_count * 3; s.para_changed = cp_para_changed(0, s.para_words);
        std::size_t plen = s.para_words > 0 ? static_cast<std::size_t>(s.para_words) * 6 - 1 : 0;
        s.para_buf.resize(plen, ' ');
        for (int w = 0; w < s.para_words; w++) {
            cp_para_patch(s.para_buf.data(), w, w == s.para_changed ? 0 : w);
        }
        s.para_text = make_text(s.pt.height * 0.30, sw.white, false);
        check_rc(ferro_set_f64(s.para_text.handle(), props::line_height, s.pt.height * 0.30 * 1.4));
        s.para_text.width(s.pw - 2.0 * PW_GAP);
        check_rc(ferro_set_i64(s.para_text.handle(), props::text_wrapping, static_cast<std::int64_t>(TextWrapping::Wrap)));
        Canvas::set_left(s.para_text, PW_GAP); Canvas::set_top(s.para_text, PW_GAP);
        set_str(s.para_text, props::text, s.para_buf);
        p7.add_child(s.para_text);
        Canvas::set_left(p7, s.pw); Canvas::set_top(p7, s.ph * 2.0); patches.add_child(p7);

        // 8. Pile
        auto p8 = make_patch_box(s.pw, s.ph);
        int pic = s.pt.columns - 1 < 1 ? 1 : s.pt.columns - 1;
        int pir = s.pt.rows - 1 < 1 ? 1 : s.pt.rows - 1;
        s.pile_count = pic * pir;
        for (int i = 0; i < s.pile_count; i++) {
            auto t = make_tile(sw, chw, chh, s.pt.height, 0.0, &sw.pile_trans[i % 8], i, false);
            Canvas::set_left(t.border, PW_GAP + static_cast<double>(i % pic) * (s.pt.width + PW_GAP));
            Canvas::set_top(t.border, PW_GAP + static_cast<double>(i / pic) * (s.pt.height + PW_GAP));
            p8.add_child(t.border);
            s.pile_tiles.push_back(std::move(t.border));
        }
        s.pile_opaque = 0;
        set_handle(s.pile_tiles[0], props::background, sw.pile_opaque);
        Canvas::set_left(p8, s.pw * 2.0); Canvas::set_top(p8, s.ph * 2.0); patches.add_child(p8);

        // 9. Chat pane
        std::uint8_t gpx[32 * 32 * 4];
        for (int f = 0; f < 8; f++) {
            cp_gif_frame_rgba(f, gpx);
            s.chat_gif_bmps.push_back(Bitmap::from_pixels(32, 32, gpx, sizeof gpx, 128, FERRO_PIXEL_RGBA8888, FERRO_ALPHA_OPAQUE));
        }
        s.chat_list_stack = StackPanel::create();
        set_thickness(s.chat_list_stack, props::margin, 8, 8, 8, 0);
        for (int i = 0; i < CHAT_TURN_LEN; i++) {
            auto& cs = s.chat_slots[i];
            cs.kind = cp_chat_block_kind(i);
            if (cs.kind == CHAT_KIND_USER) {
                auto tb = make_text(CHAT_TEXT, sw.white, false);
                tb.text(cp_chat_block_text(i));
                check_rc(ferro_set_f64(tb.handle(), props::line_height, CHAT_TEXT * 1.4));
                check_rc(ferro_set_i64(tb.handle(), props::text_wrapping, static_cast<std::int64_t>(TextWrapping::Wrap)));
                auto b = Border::create(); set_handle(b, props::background, sw.chat_user);
                set_corner(b, 10.0); set_thickness(b, props::padding, 10, 6, 10, 6);
                b.horizontal_alignment(HorizontalAlignment::Right); set_thickness(b, props::margin, 0, 0, 0, 8);
                b.add_child(tb); cs.root = std::move(b); cs.text_obj = std::move(tb);
            } else if (cs.kind == CHAT_KIND_HEADING || cs.kind == CHAT_KIND_PARAGRAPH) {
                double sz = cs.kind == CHAT_KIND_HEADING ? CHAT_HEADING_TEXT : CHAT_TEXT;
                auto tb = make_text(sz, sw.white, cs.kind == CHAT_KIND_HEADING);
                check_rc(ferro_set_f64(tb.handle(), props::line_height, sz * 1.4));
                check_rc(ferro_set_i64(tb.handle(), props::text_wrapping, static_cast<std::int64_t>(TextWrapping::Wrap)));
                set_thickness(tb, props::margin, 0, 0, 0, 8);
                cs.root = tb; cs.text_obj = std::move(tb);
            } else if (cs.kind == CHAT_KIND_CODE) {
                auto tb = make_text(CHAT_CODE_TEXT, sw.white, false);
                check_rc(ferro_set_f64(tb.handle(), props::line_height, CHAT_CODE_TEXT * 1.4));
                check_rc(ferro_set_i64(tb.handle(), props::text_wrapping, static_cast<std::int64_t>(TextWrapping::Wrap)));
                auto b = Border::create(); set_handle(b, props::background, sw.chat_panel);
                set_corner(b, 6.0); set_thickness(b, props::padding, 8, 8, 8, 8); set_thickness(b, props::margin, 0, 0, 0, 8);
                b.add_child(tb); cs.root = std::move(b); cs.text_obj = std::move(tb);
            } else if (cs.kind == CHAT_KIND_GIF) {
                auto img = Image::create(); img.width(CHAT_GIF_SIZE).height(CHAT_GIF_SIZE);
                set_handle(img, props::source, s.chat_gif_bmps[0]); set_thickness(img, props::margin, 0, 0, 0, 8);
                cs.root = img; cs.gif_obj = std::move(img);
            } else if (cs.kind == CHAT_KIND_BUTTONS) {
                static constexpr const char* BL[3] = {"Apply", "Show diff", "Dismiss"};
                auto row = StackPanel::create();
                row.orientation(Orientation::Horizontal).spacing(6.0); set_thickness(row, props::margin, 0, 0, 0, 8);
                for (int k = 0; k < 3; k++) { auto btn = Button::create(); btn.content(BL[k]); row.add_child(btn); }
                cs.root = std::move(row);
            } else {
                auto st = StackPanel::create(); set_thickness(st, props::margin, 0, 0, 0, 8);
                for (int r = 0; r < 6; r++) {
                    auto line = Grid::create(); set_str(line, EP.col_defs, "*,*,*,*");
                    for (int c = 0; c < 4; c++) {
                        auto cell = make_text(CHAT_CODE_TEXT, sw.white, r == 0);
                        cell.text(TABLE_CELLS[r][c]);
                        check_rc(ferro_set_f64(cell.handle(), props::line_height, CHAT_CODE_TEXT * 1.4));
                        Grid::set_column(cell, c); line.add_child(cell);
                    }
                    auto b = Border::create();
                    if (r == 0 || (r % 2) == 1) set_handle(b, props::background, sw.chat_panel);
                    set_thickness(b, props::padding, 6, 3, 6, 3); b.add_child(line);
                    cs.table_rows.push_back(std::move(b));
                }
                cs.root = std::move(st);
            }
        }
        s.chat_scroller = ScrollViewer::create();
        check_rc(ferro_set_i64(s.chat_scroller.handle(), props::vertical_scroll_bar_visibility, static_cast<std::int64_t>(ScrollBarVisibility::Hidden)));
        check_rc(ferro_set_i64(s.chat_scroller.handle(), props::horizontal_scroll_bar_visibility, static_cast<std::int64_t>(ScrollBarVisibility::Disabled)));
        s.chat_scroller.add_child(s.chat_list_stack);

        s.chat_spinner_tilt = RotateTransform::create();
        auto sp = Border::create(); sp.width(CHAT_SPINNER_SIZE).height(CHAT_SPINNER_SIZE);
        set_corner(sp, CHAT_SPINNER_SIZE * 0.5); set_handle(sp, props::border_brush, sw.palette[5]);
        set_thickness(sp, props::border_thickness, 2.5, 2.5, 2.5, 2.5);
        set_handle(sp, props::render_transform, s.chat_spinner_tilt);
        s.chat_status_tb = make_text(CHAT_TEXT, sw.white, false); check_rc(ferro_set_f64(s.chat_status_tb.handle(), props::line_height, CHAT_TEXT * 1.4));
        auto sline = StackPanel::create();
        sline.orientation(Orientation::Horizontal).spacing(6.0).vertical_alignment(VerticalAlignment::Center);
        set_thickness(sline, props::margin, 8, 0, 8, 0);
        sline.add_child(sp); sline.add_child(s.chat_status_tb);
        auto sbar = Border::create(); set_handle(sbar, props::background, sw.chat_panel);
        Grid::set_row(sbar, 1); sbar.add_child(sline);
        auto croot = Grid::create(); croot.width(CHAT_WIDTH);
        set_handle(croot, props::background, sw.chat_bg); set_str(croot, EP.row_defs, "*,28");
        Grid::set_column(croot, 1); croot.add_child(s.chat_scroller); croot.add_child(sbar);

        auto body = Grid::create(); set_str(body, EP.col_defs, "*,320"); Grid::set_row(body, 2);
        body.add_child(patches); body.add_child(croot);

        s.root = Grid::create(); set_handle(s.root, props::background, sw.wall_bg);
        set_str(s.root, EP.row_defs, "56,24,*");
        auto top = make_top_bar(sw, "Patchwork");
        s.root.add_child(top); s.root.add_child(s.clock); s.root.add_child(body);

        if (use_signals) {
            s.slot_clock = ferro_signal_new(FERRO_SIGNAL_TEXT);
            s.slot_spin = s.sig_tbl->create_f64(0.0);
            ferro_signal_bind(s.slot_clock, s.clock.handle(), props::text);
            s.slot_spin.bind(s.chat_spinner_tilt, props::angle);
        }
        s.on_frame(sw, 0);
        return s;
    }

    void on_frame(const Swatches& sw, std::int32_t frame) {
        char buf[64];
        int n = std::snprintf(buf, sizeof buf, "frame %06d", frame);
        double spin = static_cast<double>(frame) * CHAT_SPIN_DEGREES;
        if (use_signals) {
            check_rc(ferro_signal_set_str(slot_clock, buf, n));
            slot_spin.set(spin);
        } else {
            set_str(clock, props::text, std::string_view(buf, static_cast<std::size_t>(n)));
            chat_spinner_tilt.angle(spin);
        }

        int rf = cp_inturn_changed_row(recolor_turn, frame) * pt.columns;
        for (int idx = rf; idx < rf + pt.columns; idx++) {
            int c = (idx + cp_inturn_step(recolor_turn, idx, frame)) % 8;
            set_handle(recolor_tiles[static_cast<std::size_t>(idx)], props::background, sw.palette[c]);
        }

        int moves = frame / PW_CARD_FRAMES;
        if (moves != card_moves) {
            card_moves = moves;
            int begun = moves * PW_CARD_FRAMES;
            int wanted[64];
            for (int p = 0; p < card_places; p++) {
                int wid = -1; double top = 0;
                wanted[p] = cp_cards_place(cards_spec, p, begun, &wid, &top) ? wid : -1;
            }
            for (int pi = 0; pi < card_places; pi++) {
                if (!card_pool[static_cast<std::size_t>(pi)].attached) continue;
                bool keep = false;
                for (int p = 0; p < card_places; p++) if (wanted[p] == card_pool[static_cast<std::size_t>(pi)].id) keep = true;
                if (!keep) {
                    cards_patch.remove_child(card_pool[static_cast<std::size_t>(pi)].root);
                    card_pool[static_cast<std::size_t>(pi)].attached = false;
                    card_pool[static_cast<std::size_t>(pi)].id = -1;
                }
            }
            int total_t = cards_spec.columns * cards_spec.rows;
            for (int p = 0; p < card_places; p++) {
                int wid = wanted[p];
                if (wid < 0) { card_placed[static_cast<std::size_t>(p)] = -1; continue; }
                int found = -1;
                for (int pi = 0; pi < card_places; pi++)
                    if (card_pool[static_cast<std::size_t>(pi)].attached && card_pool[static_cast<std::size_t>(pi)].id == wid) { found = pi; break; }
                if (found < 0) {
                    for (int pi = 0; pi < card_places; pi++)
                        if (!card_pool[static_cast<std::size_t>(pi)].attached) { found = pi; break; }
                    if (found >= 0) {
                        auto& pc = card_pool[static_cast<std::size_t>(found)];
                        pc.id = wid;
                        set_handle(pc.header, props::background, sw.gradient_end[wid % 8]);
                        int tn = std::snprintf(buf, sizeof buf, "Group %05d", wid % 100000);
                        set_str(pc.title, props::text, std::string_view(buf, static_cast<std::size_t>(tn)));
                        for (std::size_t i = 0; i < pc.tiles.size(); i++) {
                            int tidx = static_cast<int>((static_cast<std::int64_t>(wid) * total_t + static_cast<std::int64_t>(i)) % 100000LL);
                            bind_tile(sw, pc.tiles[i], tidx, sw.palette[tidx % 8]);
                        }
                        cards_patch.add_child(pc.root);
                        pc.attached = true;
                    }
                }
                if (found >= 0) card_pool[static_cast<std::size_t>(found)].root.z_index(p);
                card_placed[static_cast<std::size_t>(p)] = found;
            }
        }
        for (int p = 0; p < card_places; p++) {
            int pi = card_placed[static_cast<std::size_t>(p)];
            if (pi >= 0) {
                int wid; double top;
                if (!cp_cards_place(cards_spec, p, frame, &wid, &top)) top = -cards_spec.height;
                card_pool[static_cast<std::size_t>(pi)].shift.y(top);
            }
        }

        if (reorder_count >= 2) {
            int swap = cp_reorder_swap(frame, reorder_count);
            int prev = reorder_swapped;
            if (swap != prev) {
                if (prev >= 0) check_rc(ferro_panel_move_child(reorder_wrap.handle(), prev, prev + 1));
                check_rc(ferro_panel_move_child(reorder_wrap.handle(), swap, swap + 1));
                reorder_swapped = swap;
            }
        }

        int df = cp_inturn_changed_row(deep_turn, frame) * deep_turn.columns;
        for (int idx = df; idx < df + deep_turn.columns; idx++) {
            int num = (idx * 7 + cp_inturn_step(deep_turn, idx, frame)) % 1000;
            int dn = std::snprintf(buf, sizeof buf, "%03d", num);
            set_str(deep_numbers[static_cast<std::size_t>(idx)], props::text, std::string_view(buf, static_cast<std::size_t>(dn)));
        }

        int first = cp_scroll_first(frame, scroll_total, scroll_visible);
        if (first != scroll_last_first) {
            if (first == scroll_last_first + 1 && scroll_visible > 0) {
                FrameEncoder::clear(scroll_rows[0]);
                scroll_stack.remove_child(scroll_rows[0]);
                for (int r = 0; r < scroll_visible - 1; r++) scroll_rows[static_cast<std::size_t>(r)] = std::move(scroll_rows[static_cast<std::size_t>(r + 1)]);
                auto nr = make_scroll_row_batched(scroll_enc, pt, first + scroll_visible - 1);
                scroll_stack.add_child(nr);
                scroll_rows[static_cast<std::size_t>(scroll_visible - 1)] = std::move(nr);
            } else {
                for (auto& old : scroll_rows) { FrameEncoder::clear(old); scroll_stack.remove_child(old); }
                for (int r = 0; r < scroll_visible; r++) {
                    scroll_rows[static_cast<std::size_t>(r)] = make_scroll_row_batched(scroll_enc, pt, first + r);
                    scroll_stack.add_child(scroll_rows[static_cast<std::size_t>(r)]);
                }
            }
            scroll_last_first = first;
        }

        cp_para_patch(para_buf.data(), para_changed, para_changed);
        para_changed = cp_para_changed(frame, para_words);
        cp_para_patch(para_buf.data(), para_changed, frame % 100000);
        set_str(para_text, props::text, para_buf);

        set_handle(pile_tiles[static_cast<std::size_t>(pile_opaque)], props::background, sw.pile_trans[pile_opaque % 8]);
        pile_opaque = static_cast<int>((static_cast<std::int64_t>(frame) * PW_JUMP) % pile_count);
        set_handle(pile_tiles[static_cast<std::size_t>(pile_opaque)], props::background, sw.pile_opaque);

        int gidx = (frame / CHAT_GIF_HOLD) % 8;
        set_handle(chat_slots[11].gif_obj, props::source, chat_gif_bmps[static_cast<std::size_t>(gidx)]);
        chat_token_count += CHAT_TOKENS_PER_FRAME;
        CpChatToken arr = cp_chat_token_after(chat_token_count);
        int sn = std::snprintf(buf, sizeof buf, "%s... (%06d tokens)", cp_chat_doing(arr.block % CHAT_TURN_LEN), arr.count % 1000000);
        set_str(chat_status_tb, props::text, std::string_view(buf, static_cast<std::size_t>(sn)));
        int before = chat_last_block;
        chat_last_block = arr.block;
        if (before >= 0 && before != arr.block) bind_chat_slot(chat_slots[before % CHAT_TURN_LEN], before, 999999);
        if (arr.block < CHAT_TURN_LEN && arr.block > before) {
            for (int b = before + 1; b <= arr.block && b < CHAT_TURN_LEN; b++) chat_list_stack.add_child(chat_slots[b].root);
        }
        bind_chat_slot(chat_slots[arr.block % CHAT_TURN_LEN], arr.block, arr.shown);
        set_str(chat_scroller, props::offset, "0,100000");

        if (use_signals) sig_tbl->apply();
    }
};

int env_int(const char* k, int def) { const char* v = std::getenv(k); return (v && *v) ? std::atoi(v) : def; }
double env_f64(const char* k, double def) { const char* v = std::getenv(k); return (v && *v) ? std::atof(v) : def; }

}  // namespace

int main() {
    const char* scenario = std::getenv("PERF_SCENARIO");
    if (!scenario || !*scenario) scenario = "gauntlet";
    int def_tier = std::strcmp(scenario, "wall") == 0 ? 20 : (std::strcmp(scenario, "patchwork") == 0 ? 17 : 16);
    int tier = env_int("PERF_TIER", def_tier);
    const char* mode = std::getenv("PERF_MODE");
    if (!mode || !*mode) mode = "direct";
    bool use_signals = std::strcmp(mode, "signals") == 0;
    int warmup = env_int("GATE_WARMUP", 60);
    int frames = env_int("GATE_FRAMES", 240);
    double scale = env_f64("GATE_SCALE", 2.0);
    const char* capture_path = std::getenv("PERF_CAPTURE_PATH");

    headless::init();
    EP.row_defs = ferro_property_id("RowDefinitions", 14);
    EP.col_defs = ferro_property_id("ColumnDefinitions", 17);
    Swatches sw = Swatches::create();
    CustomClasses cls = register_classes();

    auto window = Window::create();
    std::int64_t t_setup0 = now_ns();
    std::vector<double> mut_s(static_cast<std::size_t>(frames));
    std::vector<double> eng_s(static_cast<std::size_t>(frames));
    std::vector<double> wall_s(static_cast<std::size_t>(frames));
    std::int64_t rendered_before = 0, rendered_after = 0;
    double setup_ms = 0.0;

    if (std::strcmp(scenario, "wall") == 0) {
        auto scr = WallScreen::build(sw, tier, use_signals);
        set_handle(window, props::content, scr.root);
        window.show();
        headless::resize(window, WIN_WIDTH, WIN_HEIGHT, scale);
        headless::render(window);
        setup_ms = static_cast<double>(now_ns() - t_setup0) / 1e6;
        for (int k = 1; k <= warmup; k++) { scr.on_frame(k); headless::render(window); }
        rendered_before = headless::render(window);
        for (int i = 0; i < frames; i++) {
            std::int64_t t0 = now_ns();
            scr.on_frame(warmup + 1 + i);
            std::int64_t t1 = now_ns();
            rendered_after = headless::render(window);
            std::int64_t t2 = now_ns();
            mut_s[static_cast<std::size_t>(i)] = static_cast<double>(t1 - t0) / 1e6;
            eng_s[static_cast<std::size_t>(i)] = static_cast<double>(t2 - t1) / 1e6;
            wall_s[static_cast<std::size_t>(i)] = static_cast<double>(t2 - t0) / 1e6;
        }
    } else if (std::strcmp(scenario, "patchwork") == 0) {
        auto scr = PatchworkScreen::build(sw, cls, tier, use_signals);
        set_handle(window, props::content, scr.root);
        window.show();
        headless::resize(window, WIN_WIDTH, WIN_HEIGHT, scale);
        headless::render(window);
        setup_ms = static_cast<double>(now_ns() - t_setup0) / 1e6;
        for (int k = 1; k <= warmup; k++) { scr.on_frame(sw, k); headless::render(window); }
        rendered_before = headless::render(window);
        for (int i = 0; i < frames; i++) {
            std::int64_t t0 = now_ns();
            scr.on_frame(sw, warmup + 1 + i);
            std::int64_t t1 = now_ns();
            rendered_after = headless::render(window);
            std::int64_t t2 = now_ns();
            mut_s[static_cast<std::size_t>(i)] = static_cast<double>(t1 - t0) / 1e6;
            eng_s[static_cast<std::size_t>(i)] = static_cast<double>(t2 - t1) / 1e6;
            wall_s[static_cast<std::size_t>(i)] = static_cast<double>(t2 - t0) / 1e6;
        }
    } else {
        auto scr = GauntletScreen::build(sw, cls, tier, scale, use_signals);
        set_handle(window, props::content, scr.root);
        window.show();
        headless::resize(window, WIN_WIDTH, WIN_HEIGHT, scale);
        headless::render(window);
        setup_ms = static_cast<double>(now_ns() - t_setup0) / 1e6;
        for (int k = 1; k <= warmup; k++) { scr.on_frame(sw, k); headless::render(window); }
        rendered_before = headless::render(window);
        for (int i = 0; i < frames; i++) {
            std::int64_t t0 = now_ns();
            scr.on_frame(sw, warmup + 1 + i);
            std::int64_t t1 = now_ns();
            rendered_after = headless::render(window);
            std::int64_t t2 = now_ns();
            mut_s[static_cast<std::size_t>(i)] = static_cast<double>(t1 - t0) / 1e6;
            eng_s[static_cast<std::size_t>(i)] = static_cast<double>(t2 - t1) / 1e6;
            wall_s[static_cast<std::size_t>(i)] = static_cast<double>(t2 - t0) / 1e6;
        }
    }

    if (capture_path && *capture_path) headless::png_write(window, capture_path);

    char bench_name[64];
    std::snprintf(bench_name, sizeof bench_name, "%s/%d", scenario, tier);
    cp_print_gate("CPP", bench_name, mode, scale, warmup, frames, setup_ms,
                  mut_s.data(), eng_s.data(), wall_s.data(),
                  rendered_after - rendered_before, ferro_handle_count());
    return 0;
}
