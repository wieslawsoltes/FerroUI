//! Zig Cranpose benchmark suite over `bindings/zig/full/ferroui.zig` (Issue #2552, Epic #2549).
const std = @import("std");
const ui = @import("ferroui");
const props = ui.props;
const c = ui.c;
const ctrl = ui.abi.controls;
const draw = ui.abi.drawing;
const hl = ui.abi.headless;
const vals = ui.abi.values;
const sigs = ui.abi.signals;

const cp = @cImport({
    @cInclude("time.h");
    @cInclude("stdio.h");
    @cInclude("stdlib.h");
    @cInclude("string.h");
    @cInclude("cranpose_data.h");
});

const alloc = std.heap.c_allocator;

fn nowNs() i64 {
    var ts: cp.struct_timespec = undefined;
    _ = cp.clock_gettime(cp.CLOCK_MONOTONIC, &ts);
    return @as(i64, @intCast(ts.tv_sec)) * 1_000_000_000 + @as(i64, @intCast(ts.tv_nsec));
}

fn chk(rc: ui.Status) void {
    if (rc != 0) {
        std.debug.print("cranpose_zig error ({d}): {s}\n", .{ rc, ui.lastError() });
        std.process.exit(1);
    }
}

var p_row_defs: i64 = 0;
var p_col_defs: i64 = 0;
var p_text_trimming: i64 = 0;

inline fn setH(h: ui.Handle, p: i64, v: ui.Handle) void { chk(c.ferro_set_handle(h, p, v)); }
inline fn setF(h: ui.Handle, p: i64, v: f64) void { chk(c.ferro_set_f64(h, p, v)); }
inline fn setI(h: ui.Handle, p: i64, v: i64) void { chk(c.ferro_set_i64(h, p, v)); }
inline fn setB(h: ui.Handle, p: i64, v: bool) void { chk(c.ferro_set_bool(h, p, v)); }
inline fn setS(h: ui.Handle, p: i64, s: []const u8) void { chk(c.ferro_set_str(h, p, s.ptr, @intCast(s.len))); }
inline fn setCStr(h: ui.Handle, p: i64, s: [*:0]const u8) void { chk(c.ferro_set_str(h, p, s, @intCast(std.mem.len(s)))); }
inline fn addCh(parent: ui.Handle, child: ui.Handle) void { chk(c.ferro_add_child(parent, child)); }
inline fn remCh(parent: ui.Handle, child: ui.Handle) void { _ = c.ferro_remove_child(parent, child); }
inline fn rel(h: ui.Handle) void { _ = c.ferro_release(h); }
inline fn create(tid: i64) ui.Handle {
    const h = c.ferro_create(tid);
    if (h == 0) { std.debug.print("create failed: {s}\n", .{ui.lastError()}); std.process.exit(1); }
    return h;
}
inline fn setThick(h: ui.Handle, p: i64, l: f64, t: f64, r: f64, b: f64) void {
    const v = ui.FerroValue.thickness(l, t, r, b);
    chk(vals.set_value(h, p, &v) catch unreachable);
}
inline fn setCorner(h: ui.Handle, r: f64) void {
    var buf: [32]u8 = undefined;
    const n = cp.snprintf(&buf, buf.len, "%.4g", r);
    setS(h, props.corner_radius.property_id, buf[0..@intCast(n)]);
}
fn makeBrush(argb: i64) ui.Handle {
    const b = create(ui.SolidColorBrush.type_id);
    const v = ui.FerroValue.color(argb);
    chk(vals.set_value(b, props.color.property_id, &v) catch unreachable);
    return b;
}

const Swatches = struct {
    white: ui.Handle, black: ui.Handle, ink: ui.Handle, body: ui.Handle, muted: ui.Handle,
    hairline: ui.Handle, up: ui.Handle, down: ui.Handle, surface: ui.Handle, top_bar: ui.Handle,
    subtitle: ui.Handle, wall_bg: ui.Handle, layer_bg: ui.Handle, nested_bg: ui.Handle,
    pile_opaque: ui.Handle, chat_bg: ui.Handle, chat_user: ui.Handle, chat_panel: ui.Handle,
    palette: [8]ui.Handle, chip_bg: [8]ui.Handle, gradient_end: [8]ui.Handle,
    level_bg: [2]ui.Handle, pile_trans: [8]ui.Handle,
    draw_hairline: i64, draw_palette: [8]i64, draw_chart_pens: [8]i64,

    fn init() !Swatches {
        var s: Swatches = undefined;
        s.white = makeBrush(0xFFFFFFFF); s.black = makeBrush(0xFF000000);
        s.ink = makeBrush(0xFF0F172A); s.body = makeBrush(0xFF334155);
        s.muted = makeBrush(0xFF64748B); s.hairline = makeBrush(0xFFE2E8F0);
        s.up = makeBrush(0xFF15803D); s.down = makeBrush(0xFFB91C1C);
        s.surface = makeBrush(0xFFF1F5F9); s.top_bar = makeBrush(0xFF0F172A);
        s.subtitle = makeBrush(0xFF94A3B8); s.wall_bg = makeBrush(cp.WALL_BACKGROUND_ARGB);
        s.layer_bg = makeBrush(0xC01E293B); s.nested_bg = makeBrush(0xE6FFFFFF);
        s.pile_opaque = makeBrush(cp.PW_PILE_OPAQUE_ARGB); s.chat_bg = makeBrush(cp.CHAT_BG_ARGB);
        s.chat_user = makeBrush(cp.CHAT_USER_ARGB); s.chat_panel = makeBrush(cp.CHAT_PANEL_ARGB);
        s.draw_hairline = try ctrl.draw_brush(0xFFE2E8F0);
        for (0..8) |i| {
            s.palette[i] = makeBrush(cp.PALETTE_ARGB[i]);
            s.chip_bg[i] = makeBrush(cp.CHIP_BG_ARGB[i]);
            s.gradient_end[i] = makeBrush(cp.GRADIENT_END_ARGB[i]);
            s.pile_trans[i] = makeBrush((cp.PALETTE_ARGB[i] & 0x00FFFFFF) | (cp.PW_PILE_ALPHA << 24));
            s.draw_palette[i] = try ctrl.draw_brush(cp.PALETTE_ARGB[i]);
            s.draw_chart_pens[i] = try ctrl.draw_pen(cp.PALETTE_ARGB[i], cp.PW_CHART_STROKE);
        }
        s.level_bg[0] = makeBrush(cp.LEVEL_BG_ARGB[0]);
        s.level_bg[1] = makeBrush(cp.LEVEL_BG_ARGB[1]);
        return s;
    }
};

fn makeText(sz: f64, fg: ui.Handle, bold: bool) ui.Handle {
    const tb = create(ui.TextBlock.type_id);
    setF(tb, props.font_size.property_id, sz);
    setH(tb, props.foreground.property_id, fg);
    if (bold) setS(tb, props.font_weight.property_id, "Bold");
    return tb;
}

fn makeParagraph(sz: f64, fg: ui.Handle, max_lines: i64, bold: bool) ui.Handle {
    const tb = makeText(sz, fg, bold);
    setF(tb, props.line_height.property_id, sz * 1.4);
    setI(tb, props.max_lines.property_id, max_lines);
    setI(tb, props.text_wrapping.property_id, @intFromEnum(ui.TextWrapping.wrap));
    setS(tb, p_text_trimming, "CharacterEllipsis");
    return tb;
}

fn makeTopBar(sw: *const Swatches, title: []const u8) ui.Handle {
    const t = makeText(18.0, sw.white, true); setS(t, props.text.property_id, title);
    const sub = makeText(12.0, sw.subtitle, false); setS(sub, props.text.property_id, "FerroUI Zig C ABI Cranpose Benchmark");
    const col = create(ui.StackPanel.type_id);
    setI(col, props.vertical_alignment.property_id, @intFromEnum(ui.VerticalAlignment.center));
    addCh(col, t); addCh(col, sub); rel(t); rel(sub);
    const bar = create(ui.Border.type_id);
    setH(bar, props.background.property_id, sw.top_bar);
    setThick(bar, props.padding.property_id, 16, 0, 16, 0);
    addCh(bar, col); rel(col);
    return bar;
}

// ==================== CUSTOM CONTROLS ====================
const BarInst = struct {
    kind: i32 = 0, radius: f64 = 0, track_brush: i64 = 0, fill_brush: i64 = 0,
    base_cents: i32 = 0, swing_cents: i32 = 0, step: i32 = 0, phase: i32 = 0, card: i32 = 0, frame: i32 = 0,
};
const SparkInst = struct { card: i32 = 0, frame: i32 = 0, fill_brush: i64 = 0, line_pen: i64 = 0 };
const ChartsInst = struct { geoms: []ui.Handle, pens: []i64 };

fn barRender(data: ?*anyopaque, obj: ui.Handle, ctx: i64) callconv(.c) ui.Status {
    const st: *BarInst = @ptrCast(@alignCast(data orelse return 0));
    const bw = ctrl.layout_bounds_width(obj) catch return 0;
    const bh = ctrl.layout_bounds_height(obj) catch return 0;
    if (bw <= 0.0 or bh <= 0.0) return 0;
    const share = if (st.kind == 0)
        cp.cp_ticker_share(st.base_cents, st.swing_cents, st.step, st.phase, st.frame)
    else
        @as(f64, @floatFromInt(cp.cp_progress_permille(st.card, st.frame))) / 1000.0;
    const rc = ctrl.draw_rect(ctx, 0, 0, bw, bh, st.radius, st.radius, st.track_brush, 0) catch return -1;
    if (rc != 0) return rc;
    const fw = bw * share;
    if (fw > 0.0) return ctrl.draw_rect(ctx, 0, 0, fw, bh, st.radius, st.radius, st.fill_brush, 0) catch return -1;
    return 0;
}

fn sparkRender(data: ?*anyopaque, obj: ui.Handle, ctx: i64) callconv(.c) ui.Status {
    const st: *SparkInst = @ptrCast(@alignCast(data orelse return 0));
    const w = ctrl.layout_bounds_width(obj) catch return 0;
    const h = ctrl.layout_bounds_height(obj) catch return 0;
    if (w <= 0.0 or h <= 0.0) return 0;
    const step = w / @as(f64, @floatFromInt(cp.SPARK_POINTS - 1));
    const ab = draw.path_begin(ui.constants.FERRO_FILL_NONZERO) catch return 0;
    const sb = draw.path_begin(ui.constants.FERRO_FILL_NONZERO) catch return 0;
    if (ab <= 0 or sb <= 0) return 0;
    _ = draw.path_figure(ab, 0.0, h, true) catch {};
    for (0..cp.SPARK_POINTS) |i| {
        const px = @as(f64, @floatFromInt(i)) * step;
        const py = h * (1.0 - cp.cp_spark_value(st.card, @intCast(i), st.frame));
        _ = draw.path_line_to(ab, px, py) catch {};
        if (i == 0) _ = draw.path_figure(sb, px, py, false) catch {}
        else _ = draw.path_line_to(sb, px, py) catch {};
    }
    _ = draw.path_line_to(ab, w, h) catch {};
    _ = draw.path_end_figure(ab, true) catch {};
    _ = draw.path_end_figure(sb, false) catch {};
    const ag = draw.path_finish(ab) catch 0;
    const sg = draw.path_finish(sb) catch 0;
    if (ag != 0) { _ = draw.draw_geometry(ctx, ag, st.fill_brush, 0) catch {}; rel(ag); }
    if (sg != 0) { _ = draw.draw_geometry(ctx, sg, 0, st.line_pen) catch {}; rel(sg); }
    return 0;
}

fn chartsRender(data: ?*anyopaque, _: ui.Handle, ctx: i64) callconv(.c) ui.Status {
    const st: *ChartsInst = @ptrCast(@alignCast(data orelse return 0));
    for (st.geoms, st.pens) |g, p| {
        if (g != 0) _ = draw.draw_geometry(ctx, g, 0, p) catch {};
    }
    return 0;
}

const CustomClasses = struct { bar_cls: i64, bar_frame_prop: i64, spark_cls: i64, spark_frame_prop: i64, charts_cls: i64 };

fn registerClasses() !CustomClasses {
    const bar_cls = try ctrl.class_register("ZigCranposeBar", 14, ui.constants.FERRO_BASE_CONTROL);
    const bar_fp = try ctrl.property_register(bar_cls, "Frame", 5, ui.constants.FERRO_SIGNAL_I64, 0.0, "", ui.constants.FERRO_PROPERTY_AFFECTS_RENDER);
    chk(try ctrl.class_on_render(bar_cls, @ptrCast(&barRender)));
    const spark_cls = try ctrl.class_register("ZigCranposeSparkline", 20, ui.constants.FERRO_BASE_CONTROL);
    const spark_fp = try ctrl.property_register(spark_cls, "Frame", 5, ui.constants.FERRO_SIGNAL_I64, 0.0, "", ui.constants.FERRO_PROPERTY_AFFECTS_RENDER);
    chk(try ctrl.class_on_render(spark_cls, @ptrCast(&sparkRender)));
    const charts_cls = try ctrl.class_register("ZigCranposeCharts", 17, ui.constants.FERRO_BASE_CONTROL);
    chk(try ctrl.class_on_render(charts_cls, @ptrCast(&chartsRender)));
    return .{ .bar_cls = bar_cls, .bar_frame_prop = bar_fp, .spark_cls = spark_cls, .spark_frame_prop = spark_fp, .charts_cls = charts_cls };
}

const TileH = struct { border: ui.Handle, label: ui.Handle, value: ui.Handle, spot: ui.Handle };

fn makeTile(sw: *const Swatches, w: f64, h: f64, text_h: f64, pad: f64, bg: ui.Handle, idx: i32, keep: bool) TileH {
    const lbl = makeText(text_h * 0.30, sw.white, true);
    const val = makeText(text_h * 0.26, sw.white, false);
    const dot = text_h * 0.22;
    const spot = create(ui.Border.type_id);
    setF(spot, props.width.property_id, dot); setF(spot, props.height.property_id, dot);
    setCorner(spot, dot * 0.5); setI(spot, props.vertical_alignment.property_id, @intFromEnum(ui.VerticalAlignment.center));
    const line = create(ui.StackPanel.type_id);
    setI(line, props.orientation.property_id, @intFromEnum(ui.Orientation.horizontal));
    setF(line, props.spacing.property_id, dot * 0.5);
    addCh(line, spot); addCh(line, val);
    const content = create(ui.StackPanel.type_id);
    addCh(content, lbl); addCh(content, line);
    const b = create(ui.Border.type_id);
    setF(b, props.width.property_id, w); setF(b, props.height.property_id, h);
    setCorner(b, cp.WALL_CORNER); setThick(b, props.padding.property_id, pad, pad, pad, pad);
    setB(b, props.clip_to_bounds.property_id, true);
    if (bg != 0) setH(b, props.background.property_id, bg);
    addCh(b, content);
    if (idx >= 0) {
        var lb: [8]u8 = undefined; var vb: [8]u8 = undefined;
        cp.cp_wall_label(idx, &lb); cp.cp_wall_value(idx, &vb);
        setS(lbl, props.text.property_id, lb[0..5]); setS(val, props.text.property_id, vb[0..3]);
        setH(spot, props.background.property_id, sw.chip_bg[@intCast(@mod(@divTrunc(idx, 8), 8))]);
    }
    rel(line); rel(content);
    if (!keep) { rel(lbl); rel(val); rel(spot); }
    return .{ .border = b, .label = if (keep) lbl else 0, .value = if (keep) val else 0, .spot = if (keep) spot else 0 };
}

fn bindTile(sw: *const Swatches, th: TileH, idx: i32, bg: ui.Handle) void {
    var lb: [8]u8 = undefined; var vb: [8]u8 = undefined;
    cp.cp_wall_label(idx, &lb); cp.cp_wall_value(idx, &vb);
    setS(th.label, props.text.property_id, lb[0..5]); setS(th.value, props.text.property_id, vb[0..3]);
    setH(th.spot, props.background.property_id, sw.chip_bg[@intCast(@mod(@divTrunc(idx, 8), 8))]);
    if (bg != 0) setH(th.border, props.background.property_id, bg);
}

// ==================== SCREEN 1: STILL WALL ====================
const WallScreen = struct {
    root: ui.Handle, clock: ui.Handle, cursor_shift: ui.Handle,
    columns: i32, tiles: i32, tw: f64, th: f64,
    use_signals: bool, sig_tbl: ?ui.SignalTable = null, slot_clock: i64 = -1,
    slot_x: ui.Signal = undefined, slot_y: ui.Signal = undefined,

    fn build(sw: *const Swatches, tier: i32, use_signals: bool) !WallScreen {
        var tw: f64 = 0; var th: f64 = 0; cp.cp_wall_tier(tier, &tw, &th);
        const cols = cp.cp_wall_fit(cp.WALL_WIDTH, tw);
        const rows = cp.cp_wall_fit(cp.WALL_HEIGHT, th);
        const tiles = cols * rows;
        const clock = makeText(cp.WALL_CLOCK_TEXT, sw.white, false);
        setThick(clock, props.margin.property_id, 8, 0, 8, 0);
        setI(clock, props.vertical_alignment.property_id, @intFromEnum(ui.VerticalAlignment.center));
        setI(clock, props.grid_row.property_id, 1);

        const wall = create(ui.Canvas.type_id);
        setB(wall, props.clip_to_bounds.property_id, true);
        setI(wall, props.grid_row.property_id, 2);
        const pad = th * 0.06;
        var i: i32 = 0;
        while (i < tiles) : (i += 1) {
            const t = makeTile(sw, tw, th, th, pad, sw.palette[@intCast(@mod(i, 8))], i, false);
            setF(t.border, props.canvas_left.property_id, cp.WALL_GAP + @as(f64, @floatFromInt(@mod(i, cols))) * (tw + cp.WALL_GAP));
            setF(t.border, props.canvas_top.property_id, cp.WALL_GAP + @as(f64, @floatFromInt(@divTrunc(i, cols))) * (th + cp.WALL_GAP));
            addCh(wall, t.border); rel(t.border);
        }
        const cshift = create(ui.TranslateTransform.type_id);
        const cur = create(ui.Border.type_id);
        setF(cur, props.width.property_id, tw); setF(cur, props.height.property_id, th);
        setCorner(cur, cp.WALL_CORNER); setH(cur, props.border_brush.property_id, sw.white);
        setThick(cur, props.border_thickness.property_id, cp.WALL_CURSOR_WIDTH, cp.WALL_CURSOR_WIDTH, cp.WALL_CURSOR_WIDTH, cp.WALL_CURSOR_WIDTH);
        setH(cur, props.render_transform.property_id, cshift);
        addCh(wall, cur); rel(cur);

        const root = create(ui.Grid.type_id);
        setH(root, props.background.property_id, sw.wall_bg);
        setS(root, p_row_defs, "56,24,*");
        const top = makeTopBar(sw, "Still wall");
        addCh(root, top); addCh(root, clock); addCh(root, wall); rel(top); rel(wall);

        var s = WallScreen{ .root = root, .clock = clock, .cursor_shift = cshift, .columns = cols, .tiles = tiles, .tw = tw, .th = th, .use_signals = use_signals };
        if (use_signals) {
            const tbl = try ui.SignalTable.init(64);
            s.sig_tbl = tbl;
            s.slot_clock = try sigs.signal_new(ui.constants.FERRO_SIGNAL_TEXT);
            s.slot_x = try tbl.createF64(0.0);
            s.slot_y = try tbl.createF64(0.0);
            _ = try sigs.signal_bind(s.slot_clock, clock, props.text.property_id);
            _ = try s.slot_x.bind(ui.Object{ .handle = cshift }, props.x.property_id);
            _ = try s.slot_y.bind(ui.Object{ .handle = cshift }, props.y.property_id);
        }
        s.onFrame(0);
        return s;
    }

    fn onFrame(s: *WallScreen, frame: i32) void {
        var clk: [24]u8 = undefined;
        const n = cp.snprintf(&clk, clk.len, "frame %06d", frame);
        const ci = cp.cp_wall_cursor(frame, s.tiles);
        const cx = cp.WALL_GAP + @as(f64, @floatFromInt(@mod(ci, s.columns))) * (s.tw + cp.WALL_GAP);
        const cy = cp.WALL_GAP + @as(f64, @floatFromInt(@divTrunc(ci, s.columns))) * (s.th + cp.WALL_GAP);
        if (s.use_signals) {
            chk(sigs.signal_set_str(s.slot_clock, @ptrCast(&clk), @intCast(n)) catch unreachable);
            s.slot_x.setF64(cx); s.slot_y.setF64(cy);
            _ = s.sig_tbl.?.apply() catch unreachable;
        } else {
            setS(s.clock, props.text.property_id, clk[0..@intCast(n)]);
            setF(s.cursor_shift, props.x.property_id, cx);
            setF(s.cursor_shift, props.y.property_id, cy);
        }
    }
};

// ==================== SCREEN 2: GAUNTLET ====================
const TickerH = struct { q: cp.CpTicker, price: ui.Handle, change: ui.Handle, bar_obj: ui.Handle, bar: *BarInst, was_up: bool };
const CardH = struct {
    avatar: ui.Handle, title: ui.Handle, subtitle: ui.Handle, body: ui.Handle, percent: ui.Handle,
    prog_obj: ui.Handle, spark_obj: ui.Handle, prog: *BarInst, spark: *SparkInst,
    chip_b: [3]ui.Handle, chip_t: [3]ui.Handle, stat: [3]ui.Handle,
    badge: ui.Handle, badge_tilt: ui.Handle, badge_visible: bool, card_idx: i32,
};
const CardRowH = struct { root: ui.Handle, cards: []CardH };
const ClusterChipH = struct { border: ui.Handle, text: ui.Handle, rem: i32, col: i32 };
const ClusterRowH = struct { root: ui.Handle, chips: []ClusterChipH };
const LayerH = struct {
    layer: i32, tilt: ui.Handle, shift: ui.Handle, nested_tilt: ui.Handle,
    slot_tilt: ui.Signal = undefined, slot_x: ui.Signal = undefined, slot_y: ui.Signal = undefined, slot_nested: ui.Signal = undefined,
};

fn makeColsDef(cols: i32, gap: f64, out: []u8) []const u8 {
    var pos: usize = 0;
    var gb: [32]u8 = undefined;
    const gn: usize = @intCast(cp.snprintf(&gb, gb.len, "%.4g", gap));
    var i: i32 = 0;
    while (i < cols) : (i += 1) {
        if (i > 0) {
            out[pos] = ','; pos += 1;
            @memcpy(out[pos .. pos + gn], gb[0..gn]); pos += gn;
            out[pos] = ','; pos += 1;
        }
        out[pos] = '*'; pos += 1;
    }
    return out[0..pos];
}

fn fmtCents(cents: i32, buf: []u8) []const u8 {
    const a: c_int = @intCast(if (cents < 0) -cents else cents);
    const sign: [*:0]const u8 = if (cents < 0) "-" else "";
    const n = cp.snprintf(buf.ptr, buf.len, "%s%d.%02d", sign, @divTrunc(a, 100), @mod(a, 100));
    return buf[0..@intCast(n)];
}

fn fmtChange(base_c: i32, cents: i32, buf: []u8) []const u8 {
    const bp: c_int = @intCast(@divTrunc((cents - base_c) * 10000, base_c));
    const a: c_int = if (bp < 0) -bp else bp;
    const sign: [*:0]const u8 = if (bp < 0) "-" else "+";
    const n = cp.snprintf(buf.ptr, buf.len, "%s%d.%02d%%", sign, @divTrunc(a, 100), @mod(a, 100));
    return buf[0..@intCast(n)];
}

fn compactCount(v: i32, out: [*]u8, cap: usize) void {
    const vc: c_int = @intCast(v);
    if (v >= 1000) _ = cp.snprintf(out, cap, "%d.%dk", @divTrunc(vc, 1000), @divTrunc(@mod(vc, 1000), 100))
    else _ = cp.snprintf(out, cap, "%d", vc);
}

fn buildSentence(rng: *cp.CpRng, min_w: i32, max_w: i32, dot: bool, out: [*]u8, cap: usize) void {
    const count = min_w + cp.cp_rng_below(rng, max_w - min_w + 1);
    var pos: usize = 0;
    var i: i32 = 0;
    while (i < count) : (i += 1) {
        if (i > 0 and pos + 1 < cap) { out[pos] = ' '; pos += 1; }
        const w = std.mem.span(cp.WORDS[@intCast(cp.cp_rng_below(rng, 46))]);
        if (pos + w.len + 2 >= cap) break;
        @memcpy(out[pos .. pos + w.len], w);
        if (i == 0 and out[pos] >= 'a' and out[pos] <= 'z') out[pos] -= 32;
        pos += w.len;
    }
    if (dot and pos + 1 < cap) { out[pos] = '.'; pos += 1; }
    out[pos] = 0;
}

fn makePosts() ![]cp.CpPost {
    const posts = try alloc.alloc(cp.CpPost, cp.POST_COUNT);
    for (posts, 0..) |*p, idx_u| {
        const i: i32 = @intCast(idx_u);
        var rng = cp.cp_rng_new(i + 1);
        const fn_s = cp.FIRST_NAMES[@intCast(cp.cp_rng_below(&rng, 16))];
        const ln_s = cp.LAST_NAMES[@intCast(cp.cp_rng_below(&rng, 16))];
        _ = cp.cp_rng_below(&rng, 59);
        _ = cp.cp_rng_below(&rng, 1000);
        const color = cp.cp_rng_below(&rng, 8);
        p.id = i;
        _ = cp.snprintf(&p.author, p.author.len, "%s %s", fn_s, ln_s);
        p.color = color;
        buildSentence(&rng, 4, 8, false, &p.title, p.title.len);
        buildSentence(&rng, 22, 38, true, &p.body, p.body.len);
        for (0..cp.BAR_COUNT) |_| _ = cp.cp_rng_unit(&rng);
        const w0 = cp.cp_rng_below(&rng, 12);
        const w1 = cp.cp_rng_below(&rng, 12);
        const w2 = cp.cp_rng_below(&rng, 12);
        p.tag0 = cp.TAGS[@intCast(w0)]; p.tag0_color = @mod(w0, 8);
        p.tag1 = cp.TAGS[@intCast(w1)]; p.tag1_color = @mod(w1, 8);
        p.tag2 = cp.TAGS[@intCast(w2)]; p.tag2_color = @mod(w2, 8);
        _ = cp.snprintf(&p.subtitle, p.subtitle.len, "by %s . %s", &p.author, p.tag0);
        compactCount(cp.cp_rng_below(&rng, 20000), &p.stat0, p.stat0.len);
        compactCount(cp.cp_rng_below(&rng, 20000), &p.stat1, p.stat1.len);
        compactCount(cp.cp_rng_below(&rng, 20000), &p.stat2, p.stat2.len);
        _ = cp.cp_rng_below(&rng, 20000);
    }
    return posts;
}

const GauntletScreen = struct {
    root: ui.Handle, content: ui.Handle, list_shift: ui.Handle,
    tier: cp.CpGauntletTier, cls: CustomClasses,
    posts: []cp.CpPost, avatars: [cp.AVATAR_COUNT]ui.Handle,
    spark_fills: [8]i64, spark_pens: [8]i64,
    tickers: []TickerH, card_rows: []CardRowH, cluster_rows: []ClusterRowH, layers: []LayerH,
    last_first_row: i32, use_signals: bool,
    sig_tbl: ?ui.SignalTable = null, slot_w: ui.Signal = undefined, slot_sy: ui.Signal = undefined,

    fn build(sw: *const Swatches, cls: CustomClasses, tier_idx: i32, use_signals: bool) !GauntletScreen {
        var g: GauntletScreen = undefined;
        g.tier = cp.cp_gauntlet_tier(tier_idx);
        g.cls = cls; g.posts = try makePosts(); g.last_first_row = -1; g.use_signals = use_signals;
        g.sig_tbl = if (use_signals) try ui.SignalTable.init(256) else null;

        const s = g.tier.scale;
        var rgba: [cp.AVATAR_SIZE * cp.AVATAR_SIZE * 4]u8 = undefined;
        for (0..cp.AVATAR_COUNT) |i| {
            cp.cp_avatar_rgba(@intCast(i), &rgba);
            const bmp = try ui.Bitmap.fromPixels(cp.AVATAR_SIZE, cp.AVATAR_SIZE, &rgba, cp.AVATAR_SIZE * 4, ui.pixel_rgba8888, ui.alpha_opaque);
            g.avatars[i] = bmp.handle;
            const base = cp.PALETTE_ARGB[i];
            g.spark_fills[i] = try ctrl.draw_brush((base & 0x00FFFFFF) | (0x38 << 24));
            g.spark_pens[i] = try ctrl.draw_pen(base, 1.5 * s);
        }

        const ticker_panel = create(ui.WrapPanel.type_id);
        setF(ticker_panel, props.item_spacing.property_id, 4.0 * s);
        setF(ticker_panel, props.line_spacing.property_id, 4.0 * s);
        setThick(ticker_panel, props.margin.property_id, 8.0 * s, 8.0 * s, 8.0 * s, 8.0 * s);
        const raw_t = cp.cp_make_tickers(g.tier.tickers);
        defer cp.free(raw_t);
        g.tickers = try alloc.alloc(TickerH, @intCast(g.tier.tickers));
        for (g.tickers, 0..) |*th, i| {
            th.q = raw_t[i]; th.was_up = true;
            const sym = makeText(10.0 * s, sw.ink, true); setCStr(sym, props.text.property_id, @ptrCast(&th.q.symbol));
            setI(sym, props.vertical_alignment.property_id, @intFromEnum(ui.VerticalAlignment.center));
            th.price = makeText(10.0 * s, sw.body, false); setI(th.price, props.vertical_alignment.property_id, @intFromEnum(ui.VerticalAlignment.center));
            th.change = makeText(10.0 * s, sw.up, false); setI(th.change, props.vertical_alignment.property_id, @intFromEnum(ui.VerticalAlignment.center));
            th.bar_obj = create(cls.bar_cls);
            setF(th.bar_obj, props.width.property_id, 20.0 * s); setF(th.bar_obj, props.height.property_id, 4.0 * s);
            setI(th.bar_obj, props.vertical_alignment.property_id, @intFromEnum(ui.VerticalAlignment.center));
            th.bar = try alloc.create(BarInst);
            th.bar.* = .{ .kind = 0, .radius = 2.0 * s, .track_brush = sw.draw_hairline, .fill_brush = sw.draw_palette[i % 8],
                          .base_cents = th.q.base_cents, .swing_cents = th.q.swing_cents, .step = th.q.step, .phase = th.q.phase };
            chk(try ctrl.object_set_data(th.bar_obj, th.bar, null));
            const row = create(ui.StackPanel.type_id);
            setI(row, props.orientation.property_id, @intFromEnum(ui.Orientation.horizontal));
            setF(row, props.spacing.property_id, 4.0 * s);
            addCh(row, sym); addCh(row, th.price); addCh(row, th.change); addCh(row, th.bar_obj);
            const b = create(ui.Border.type_id);
            setH(b, props.background.property_id, sw.white); setCorner(b, 6.0 * s);
            setThick(b, props.padding.property_id, 6.0 * s, 3.0 * s, 6.0 * s, 3.0 * s);
            addCh(b, row); addCh(ticker_panel, b);
            rel(sym); rel(row); rel(b);
        }

        const sets: usize = if (s <= 0.16) 3 else if (s <= 0.45) 2 else 1;
        const list_stack = create(ui.StackPanel.type_id);
        g.list_shift = create(ui.TranslateTransform.type_id);
        setH(list_stack, props.render_transform.property_id, g.list_shift);
        g.card_rows = try alloc.alloc(CardRowH, sets * 5);
        g.cluster_rows = try alloc.alloc(ClusterRowH, sets);
        var cols_buf: [512]u8 = undefined; const cols_def = makeColsDef(g.tier.columns, 8.0 * s, &cols_buf);
        var cl_buf: [64]u8 = undefined; const cl_cols = makeColsDef(3, 2.0 * s, &cl_buf);
        var sh_buf: [64]u8 = undefined; const sh_n = cp.snprintf(&sh_buf, sh_buf.len, "0 %.4g %.4g 0 #3D000000", s, 3.0 * s);
        const shadow = sh_buf[0..@intCast(sh_n)];
        const flbls = [3][]const u8{ "likes", "replies", "shares" };

        var cr_idx: usize = 0;
        for (0..sets) |st| {
            for (0..5) |_| {
                const cr = &g.card_rows[cr_idx]; cr_idx += 1;
                cr.root = create(ui.Grid.type_id);
                setThick(cr.root, props.margin.property_id, 8.0 * s, 0, 8.0 * s, 8.0 * s);
                setS(cr.root, p_col_defs, cols_def);
                cr.cards = try alloc.alloc(CardH, @intCast(g.tier.columns));
                for (cr.cards, 0..) |*cv, col_i| {
                    cv.badge_visible = true; cv.card_idx = 0;
                    cv.avatar = create(ui.Image.type_id);
                    setF(cv.avatar, props.width.property_id, 32.0 * s); setF(cv.avatar, props.height.property_id, 32.0 * s);
                    setI(cv.avatar, props.stretch.property_id, @intFromEnum(ui.Stretch.uniform_to_fill));
                    const avc = create(ui.Border.type_id); setCorner(avc, 16.0 * s);
                    setB(avc, props.clip_to_bounds.property_id, true);
                    setI(avc, props.vertical_alignment.property_id, @intFromEnum(ui.VerticalAlignment.center));
                    setThick(avc, props.margin.property_id, 0, 0, 8.0 * s, 0); addCh(avc, cv.avatar);
                    cv.title = makeParagraph(13.0 * s, sw.ink, 2, true);
                    cv.subtitle = makeText(11.0 * s, sw.muted, false);
                    setI(cv.subtitle, props.max_lines.property_id, 1); setS(cv.subtitle, p_text_trimming, "CharacterEllipsis");
                    const ht = create(ui.StackPanel.type_id); setI(ht, props.vertical_alignment.property_id, @intFromEnum(ui.VerticalAlignment.center));
                    addCh(ht, cv.title); addCh(ht, cv.subtitle); setI(ht, props.grid_column.property_id, 1);
                    const hdr = create(ui.Grid.type_id); setS(hdr, p_col_defs, "Auto,*");
                    addCh(hdr, avc); addCh(hdr, ht); rel(avc); rel(ht);
                    cv.body = makeParagraph(12.0 * s, sw.body, 4, false);
                    cv.prog_obj = create(cls.bar_cls); setF(cv.prog_obj, props.height.property_id, 6.0 * s);
                    setI(cv.prog_obj, props.vertical_alignment.property_id, @intFromEnum(ui.VerticalAlignment.center));
                    cv.prog = try alloc.create(BarInst);
                    cv.prog.* = .{ .kind = 1, .radius = 3.0 * s, .track_brush = sw.draw_hairline, .fill_brush = sw.draw_palette[0] };
                    chk(try ctrl.object_set_data(cv.prog_obj, cv.prog, null));
                    cv.percent = makeText(10.0 * s, sw.muted, false); setI(cv.percent, props.vertical_alignment.property_id, @intFromEnum(ui.VerticalAlignment.center));
                    setThick(cv.percent, props.margin.property_id, 6.0 * s, 0, 0, 0); setI(cv.percent, props.grid_column.property_id, 1);
                    const prow = create(ui.Grid.type_id); setS(prow, p_col_defs, "*,Auto");
                    addCh(prow, cv.prog_obj); addCh(prow, cv.percent);
                    cv.spark_obj = create(cls.spark_cls); setF(cv.spark_obj, props.height.property_id, 36.0 * s);
                    cv.spark = try alloc.create(SparkInst);
                    cv.spark.* = .{ .fill_brush = g.spark_fills[0], .line_pen = g.spark_pens[0] };
                    chk(try ctrl.object_set_data(cv.spark_obj, cv.spark, null));
                    const cflow = create(ui.WrapPanel.type_id); setF(cflow, props.item_spacing.property_id, 4.0 * s); setF(cflow, props.line_spacing.property_id, 4.0 * s);
                    for (0..3) |k| {
                        cv.chip_t[k] = makeText(10.0 * s, sw.ink, false);
                        cv.chip_b[k] = create(ui.Border.type_id); setCorner(cv.chip_b[k], 10.0 * s);
                        setThick(cv.chip_b[k], props.padding.property_id, 8.0 * s, 3.0 * s, 8.0 * s, 3.0 * s);
                        addCh(cv.chip_b[k], cv.chip_t[k]); addCh(cflow, cv.chip_b[k]);
                    }
                    const footer = create(ui.Grid.type_id); setS(footer, p_col_defs, "*,1,*,1,*");
                    for (0..3) |k| {
                        if (k > 0) {
                            const div = create(ui.Border.type_id); setH(div, props.background.property_id, sw.hairline);
                            setI(div, props.grid_column.property_id, @intCast(k * 2 - 1)); addCh(footer, div); rel(div);
                        }
                        cv.stat[k] = makeText(12.0 * s, sw.ink, true); setI(cv.stat[k], props.horizontal_alignment.property_id, @intFromEnum(ui.HorizontalAlignment.center));
                        const fl = makeText(9.0 * s, sw.muted, false); setS(fl, props.text.property_id, flbls[k]);
                        setI(fl, props.horizontal_alignment.property_id, @intFromEnum(ui.HorizontalAlignment.center));
                        const ctr = create(ui.StackPanel.type_id); addCh(ctr, cv.stat[k]); addCh(ctr, fl);
                        setI(ctr, props.grid_column.property_id, @intCast(k * 2)); addCh(footer, ctr); rel(fl); rel(ctr);
                    }
                    const col = create(ui.StackPanel.type_id); setF(col, props.spacing.property_id, 6.0 * s);
                    addCh(col, hdr); addCh(col, cv.body); addCh(col, prow); addCh(col, cv.spark_obj); addCh(col, cflow); addCh(col, footer);
                    rel(hdr); rel(prow); rel(cflow); rel(footer);
                    const fbox = create(ui.Border.type_id);
                    setH(fbox, props.background.property_id, sw.white); setH(fbox, props.border_brush.property_id, sw.hairline);
                    setThick(fbox, props.border_thickness.property_id, 1, 1, 1, 1); setCorner(fbox, 12.0 * s);
                    const pi = @max(10.0 * s - 1.0, 0.0);
                    setThick(fbox, props.padding.property_id, pi, pi, pi, pi); setS(fbox, props.box_shadow.property_id, shadow);
                    addCh(fbox, col); rel(col);
                    const hot = makeText(9.0 * s, sw.white, true); setS(hot, props.text.property_id, "HOT");
                    cv.badge = create(ui.Border.type_id); setH(cv.badge, props.background.property_id, sw.palette[0]);
                    setCorner(cv.badge, 8.0 * s); setThick(cv.badge, props.padding.property_id, 6.0 * s, 2.0 * s, 6.0 * s, 2.0 * s);
                    setI(cv.badge, props.horizontal_alignment.property_id, @intFromEnum(ui.HorizontalAlignment.right));
                    setI(cv.badge, props.vertical_alignment.property_id, @intFromEnum(ui.VerticalAlignment.top));
                    setThick(cv.badge, props.margin.property_id, 6.0 * s, 6.0 * s, 6.0 * s, 6.0 * s);
                    setF(cv.badge, props.opacity.property_id, 0.9);
                    cv.badge_tilt = create(ui.RotateTransform.type_id); setH(cv.badge, props.render_transform.property_id, cv.badge_tilt);
                    addCh(cv.badge, hot); rel(hot);
                    const cp_box = create(ui.Panel.type_id); setI(cp_box, props.vertical_alignment.property_id, @intFromEnum(ui.VerticalAlignment.top));
                    addCh(cp_box, fbox); addCh(cp_box, cv.badge); rel(fbox);
                    setI(cp_box, props.grid_column.property_id, @intCast(col_i * 2));
                    addCh(cr.root, cp_box); rel(cp_box);
                }
                addCh(list_stack, cr.root);
            }
            const cl = &g.cluster_rows[st];
            cl.chips = try alloc.alloc(ClusterChipH, @intCast((g.tier.depth + 1) * 3));
            var ci: usize = 0; var inner: ui.Handle = 0;
            var rem: i32 = 0;
            while (rem <= g.tier.depth) : (rem += 1) {
                const row = create(ui.Grid.type_id); setS(row, p_col_defs, cl_cols);
                var col_i: i32 = 0;
                while (col_i < 3) : (col_i += 1) {
                    const txt = makeText(9.0 * s, sw.white, false); setI(txt, props.text_wrapping.property_id, @intFromEnum(ui.TextWrapping.wrap));
                    const b = create(ui.Border.type_id); setCorner(b, 2.0 * s);
                    setI(b, props.vertical_alignment.property_id, @intFromEnum(ui.VerticalAlignment.top));
                    setI(b, props.grid_column.property_id, col_i * 2);
                    addCh(b, txt); addCh(row, b);
                    cl.chips[ci] = .{ .border = b, .text = txt, .rem = rem, .col = col_i }; ci += 1;
                }
                const stack = create(ui.StackPanel.type_id); setF(stack, props.spacing.property_id, s);
                addCh(stack, row); rel(row);
                if (inner != 0) { addCh(stack, inner); rel(inner); }
                const view = create(ui.Border.type_id); setH(view, props.background.property_id, sw.level_bg[@intCast(@mod(rem, 2))]);
                setCorner(view, 4.0 * s); setThick(view, props.padding.property_id, 3.0 * s, s, s, s);
                addCh(view, stack); rel(stack);
                inner = view;
            }
            setThick(inner, props.margin.property_id, 8.0 * s, 0, 8.0 * s, 8.0 * s);
            cl.root = inner; addCh(list_stack, cl.root);
        }

        const viewport = create(ui.Border.type_id); setB(viewport, props.clip_to_bounds.property_id, true);
        addCh(viewport, list_stack); rel(list_stack);
        const area = create(ui.Grid.type_id); setB(area, props.clip_to_bounds.property_id, true);
        setI(area, props.grid_row.property_id, 1); addCh(area, viewport); rel(viewport);

        g.layers = try alloc.alloc(LayerH, @intCast(g.tier.layers));
        for (g.layers, 0..) |*lh, l_i| {
            const l: i32 = @intCast(l_i);
            lh.layer = l;
            var lbuf: [48]u8 = undefined;
            const title = makeText(13.0, sw.white, true);
            const tn = cp.snprintf(&lbuf, lbuf.len, "Stacked layer %d", l + 1);
            setS(title, props.text.property_id, lbuf[0..@intCast(tn)]);
            const cells = create(ui.StackPanel.type_id); setF(cells, props.spacing.property_id, 3.0);
            var r: i32 = 0;
            while (r < g.tier.layer_rows) : (r += 1) {
                const line = create(ui.StackPanel.type_id);
                setI(line, props.orientation.property_id, @intFromEnum(ui.Orientation.horizontal));
                setF(line, props.spacing.property_id, 3.0);
                var cc: i32 = 0;
                while (cc < cp.LAYER_COLUMNS) : (cc += 1) {
                    const cell = r * cp.LAYER_COLUMNS + cc;
                    const lbl = makeText(9.0, sw.white, false);
                    const ln = cp.snprintf(&lbuf, lbuf.len, "%d", cell + 1);
                    setS(lbl, props.text.property_id, lbuf[0..@intCast(ln)]);
                    setI(lbl, props.horizontal_alignment.property_id, @intFromEnum(ui.HorizontalAlignment.center));
                    setI(lbl, props.vertical_alignment.property_id, @intFromEnum(ui.VerticalAlignment.center));
                    const bc = create(ui.Border.type_id);
                    setH(bc, props.background.property_id, sw.palette[@intCast(cp.cp_layer_cell_color(l, cell))]);
                    setCorner(bc, 4.0); setF(bc, props.width.property_id, 22.0); setF(bc, props.height.property_id, 22.0);
                    addCh(bc, lbl); addCh(line, bc); rel(lbl); rel(bc);
                }
                addCh(cells, line); rel(line);
            }
            const hd = makeText(11.0, sw.ink, true);
            const hn = cp.snprintf(&lbuf, lbuf.len, "Nested in layer %d", l + 1);
            setS(hd, props.text.property_id, lbuf[0..@intCast(hn)]);
            const nb = makeText(11.0, sw.body, false); setS(nb, props.text.property_id, "Tilts against its panel");
            const nl = create(ui.StackPanel.type_id); setF(nl, props.spacing.property_id, 2.0); addCh(nl, hd); addCh(nl, nb);
            const nested = create(ui.Border.type_id); setH(nested, props.background.property_id, sw.nested_bg);
            setCorner(nested, 8.0); setThick(nested, props.padding.property_id, 8, 6, 8, 6);
            lh.nested_tilt = create(ui.RotateTransform.type_id); setH(nested, props.render_transform.property_id, lh.nested_tilt);
            addCh(nested, nl); rel(hd); rel(nb); rel(nl);
            const body = create(ui.StackPanel.type_id); setF(body, props.spacing.property_id, 8.0);
            addCh(body, title); addCh(body, cells); addCh(body, nested); rel(title); rel(cells); rel(nested);
            const panel = create(ui.Border.type_id); setH(panel, props.background.property_id, sw.layer_bg);
            setCorner(panel, 12.0); setThick(panel, props.padding.property_id, 10, 10, 10, 10);
            setS(panel, props.box_shadow.property_id, "0 6 18 0 #59000000");
            lh.tilt = create(ui.RotateTransform.type_id); setH(panel, props.render_transform.property_id, lh.tilt);
            addCh(panel, body); rel(body);
            const outer = create(ui.Border.type_id);
            setI(outer, props.horizontal_alignment.property_id, @intFromEnum(ui.HorizontalAlignment.left));
            setI(outer, props.vertical_alignment.property_id, @intFromEnum(ui.VerticalAlignment.top));
            lh.shift = create(ui.TranslateTransform.type_id); setH(outer, props.render_transform.property_id, lh.shift);
            addCh(outer, panel); rel(panel); addCh(area, outer); rel(outer);
            if (g.sig_tbl) |tbl| {
                lh.slot_tilt = try tbl.createF64(0.0); lh.slot_x = try tbl.createF64(0.0);
                lh.slot_y = try tbl.createF64(0.0); lh.slot_nested = try tbl.createF64(0.0);
                _ = try lh.slot_tilt.bind(ui.Object{ .handle = lh.tilt }, props.angle.property_id);
                _ = try lh.slot_x.bind(ui.Object{ .handle = lh.shift }, props.x.property_id);
                _ = try lh.slot_y.bind(ui.Object{ .handle = lh.shift }, props.y.property_id);
                _ = try lh.slot_nested.bind(ui.Object{ .handle = lh.nested_tilt }, props.angle.property_id);
            }
        }

        g.content = create(ui.Grid.type_id); setS(g.content, p_row_defs, "Auto,*");
        setI(g.content, props.horizontal_alignment.property_id, @intFromEnum(ui.HorizontalAlignment.left));
        setI(g.content, props.grid_row.property_id, 1);
        addCh(g.content, ticker_panel); addCh(g.content, area); rel(ticker_panel); rel(area);

        g.root = create(ui.Grid.type_id); setH(g.root, props.background.property_id, sw.surface);
        setS(g.root, p_row_defs, "56,*");
        const top = makeTopBar(sw, "Gauntlet");
        addCh(g.root, top); addCh(g.root, g.content); rel(top);
        if (g.sig_tbl) |tbl| {
            g.slot_w = try tbl.createF64(cp.WIN_WIDTH); g.slot_sy = try tbl.createF64(0.0);
            _ = try g.slot_w.bind(ui.Object{ .handle = g.content }, props.width.property_id);
            _ = try g.slot_sy.bind(ui.Object{ .handle = g.list_shift }, props.y.property_id);
        }
        g.onFrame(sw, 0);
        return g;
    }

    fn rebind(g: *GauntletScreen, sw: *const Swatches, first_row: i32) void {
        var buf: [64]u8 = undefined;
        var card_idx: usize = 0;
        for (g.cluster_rows, 0..) |*cl, st| {
            const base = first_row + @as(i32, @intCast(st * 6));
            for (0..5) |r| {
                const cr = &g.card_rows[card_idx]; card_idx += 1;
                const pbase = (base + @as(i32, @intCast(r))) * g.tier.columns;
                for (cr.cards, 0..) |*cv, col_i| {
                    const pi = @mod(pbase + @as(i32, @intCast(col_i)), cp.POST_COUNT);
                    const p = &g.posts[@intCast(pi)];
                    cv.card_idx = pi;
                    setH(cv.avatar, props.source.property_id, g.avatars[@intCast(@mod(p.color, cp.AVATAR_COUNT))]);
                    setCStr(cv.title, props.text.property_id, @ptrCast(&p.title));
                    setCStr(cv.subtitle, props.text.property_id, @ptrCast(&p.subtitle));
                    setCStr(cv.body, props.text.property_id, @ptrCast(&p.body));
                    cv.prog.card = pi; cv.prog.fill_brush = sw.draw_palette[@intCast(@mod(p.color, 8))];
                    cv.spark.card = pi; cv.spark.fill_brush = g.spark_fills[@intCast(@mod(p.color, 8))]; cv.spark.line_pen = g.spark_pens[@intCast(@mod(p.color, 8))];
                    setCStr(cv.chip_t[0], props.text.property_id, p.tag0); setH(cv.chip_b[0], props.background.property_id, sw.chip_bg[@intCast(@mod(p.tag0_color, 8))]);
                    setCStr(cv.chip_t[1], props.text.property_id, p.tag1); setH(cv.chip_b[1], props.background.property_id, sw.chip_bg[@intCast(@mod(p.tag1_color, 8))]);
                    setCStr(cv.chip_t[2], props.text.property_id, p.tag2); setH(cv.chip_b[2], props.background.property_id, sw.chip_bg[@intCast(@mod(p.tag2_color, 8))]);
                    setCStr(cv.stat[0], props.text.property_id, @ptrCast(&p.stat0));
                    setCStr(cv.stat[1], props.text.property_id, @ptrCast(&p.stat1));
                    setCStr(cv.stat[2], props.text.property_id, @ptrCast(&p.stat2));
                    const vis = @mod(pi, 3) == 0;
                    if (vis != cv.badge_visible) { cv.badge_visible = vis; setB(cv.badge, props.is_visible.property_id, vis); }
                }
            }
            const cl_id = @divTrunc(base, 6);
            for (cl.chips) |ch| {
                setH(ch.border, props.background.property_id, sw.palette[@intCast(@mod(cl_id + ch.rem + ch.col, 8))]);
                const n = cp.snprintf(&buf, buf.len, "d%d.%d.%d", cl_id, ch.rem, ch.col);
                setS(ch.text, props.text.property_id, buf[0..@intCast(n)]);
            }
        }
    }

    fn onFrame(g: *GauntletScreen, sw: *const Swatches, frame: i32) void {
        var buf: [64]u8 = undefined;
        const cw = cp.WIN_WIDTH * cp.cp_width_fraction(frame);
        const total_scroll = @as(f64, @floatFromInt(frame)) * cp.GAUNTLET_SCROLL_PER_FRAME;
        const row_h = @max(260.0 * g.tier.scale, 24.0);
        const first_row: i32 = @intFromFloat(total_scroll / row_h);
        const sub_y = -(total_scroll - @as(f64, @floatFromInt(first_row)) * row_h);
        if (g.use_signals) { g.slot_w.setF64(cw); g.slot_sy.setF64(sub_y); }
        else { setF(g.content, props.width.property_id, cw); setF(g.list_shift, props.y.property_id, sub_y); }
        if (first_row != g.last_first_row) { g.last_first_row = first_row; g.rebind(sw, first_row); }

        for (g.tickers) |*th| {
            const cents = cp.cp_ticker_cents(&th.q, frame);
            setS(th.price, props.text.property_id, fmtCents(cents, &buf));
            setS(th.change, props.text.property_id, fmtChange(th.q.base_cents, cents, &buf));
            const is_up = cents >= th.q.base_cents;
            if (is_up != th.was_up) { th.was_up = is_up; setH(th.change, props.foreground.property_id, if (is_up) sw.up else sw.down); }
            th.bar.frame = frame; setI(th.bar_obj, g.cls.bar_frame_prop, frame);
        }
        for (g.card_rows) |*cr| {
            for (cr.cards) |*cv| {
                const pm = cp.cp_progress_permille(cv.card_idx, frame);
                const pn = cp.snprintf(&buf, buf.len, "%d%%", @divTrunc(pm, 10));
                setS(cv.percent, props.text.property_id, buf[0..@intCast(pn)]);
                cv.prog.frame = frame; setI(cv.prog_obj, g.cls.bar_frame_prop, frame);
                cv.spark.frame = frame; setI(cv.spark_obj, g.cls.spark_frame_prop, frame);
                if (cv.badge_visible) setF(cv.badge_tilt, props.angle.property_id, cp.cp_badge_degrees(cv.card_idx, frame));
            }
        }
        for (g.layers) |*lh| {
            const deg = cp.cp_layer_degrees(lh.layer, frame);
            const lx = cp.cp_layer_x(lh.layer, frame);
            const ly = cp.cp_layer_y(lh.layer, frame);
            if (g.use_signals) {
                lh.slot_tilt.setF64(deg); lh.slot_x.setF64(lx); lh.slot_y.setF64(ly); lh.slot_nested.setF64(-deg * 0.6);
            } else {
                setF(lh.tilt, props.angle.property_id, deg);
                setF(lh.shift, props.x.property_id, lx); setF(lh.shift, props.y.property_id, ly);
                setF(lh.nested_tilt, props.angle.property_id, -deg * 0.6);
            }
        }
        if (g.sig_tbl) |tbl| _ = tbl.apply() catch unreachable;
    }
};

// ==================== SCREEN 3: PATCHWORK + CHAT ====================
const PatchCardH = struct { id: i32, root: ui.Handle, header: ui.Handle, title: ui.Handle, shift: ui.Handle, tiles: []TileH, attached: bool };
const ChatSlotH = struct { root: ui.Handle, text_obj: ui.Handle, gif_obj: ui.Handle, kind: i32, last_turn: i32, table_shown: i32, last_chars: usize, table_rows: [6]ui.Handle };

fn makePatchBox(pw: f64, ph: f64) ui.Handle {
    const cv = create(ui.Canvas.type_id);
    setF(cv, props.width.property_id, pw); setF(cv, props.height.property_id, ph); setB(cv, props.clip_to_bounds.property_id, true);
    return cv;
}

fn makeScrollRowBatched(enc: *ui.FrameEncoder, pt: cp.CpPatchTiles, row: i32) !ui.Handle {
    enc.reset();
    const pad = pt.height * 0.06; const dot = pt.height * 0.22;
    var pad_b: [32]u8 = undefined; const pad_s = pad_b[0..@intCast(cp.snprintf(&pad_b, pad_b.len, "%.4g", pad))];
    var cor_b: [32]u8 = undefined; const cor_s = cor_b[0..@intCast(cp.snprintf(&cor_b, cor_b.len, "%.4g", cp.WALL_CORNER))];
    var mar_b: [48]u8 = undefined; const mar_s = mar_b[0..@intCast(cp.snprintf(&mar_b, mar_b.len, "%.4g,0,0,%.4g", cp.PW_GAP, cp.PW_GAP))];
    var dr_b: [32]u8 = undefined; const dr_s = dr_b[0..@intCast(cp.snprintf(&dr_b, dr_b.len, "%.4g", dot * 0.5))];

    try enc.open(ui.StackPanel.type_id, 0);
    try enc.i64Val(props.orientation.property_id, @intFromEnum(ui.Orientation.horizontal));
    try enc.f64Val(props.spacing.property_id, cp.PW_GAP);
    try enc.str(props.margin.property_id, mar_s);
    var col_i: i32 = 0;
    while (col_i < pt.columns) : (col_i += 1) {
        const idx = row * pt.columns + col_i;
        var lb: [8]u8 = undefined; var vb: [8]u8 = undefined;
        cp.cp_wall_label(idx, &lb); cp.cp_wall_value(idx, &vb);
        try enc.open(ui.Border.type_id, 0);
        try enc.f64Val(props.width.property_id, pt.width); try enc.f64Val(props.height.property_id, pt.height);
        try enc.str(props.corner_radius.property_id, cor_s); try enc.str(props.padding.property_id, pad_s);
        try enc.boolVal(props.clip_to_bounds.property_id, true);
        try enc.str(props.background.property_id, std.mem.span(cp.PALETTE_HEX[@intCast(@mod(idx, 8))]));
        try enc.open(ui.StackPanel.type_id, 0);
        try enc.open(ui.TextBlock.type_id, 0);
        try enc.f64Val(props.font_size.property_id, pt.height * 0.30);
        try enc.str(props.foreground.property_id, "#FFFFFFFF");
        try enc.str(props.font_weight.property_id, "Bold");
        try enc.str(props.text.property_id, lb[0..5]);
        try enc.close();
        try enc.open(ui.StackPanel.type_id, 0);
        try enc.i64Val(props.orientation.property_id, @intFromEnum(ui.Orientation.horizontal));
        try enc.f64Val(props.spacing.property_id, dot * 0.5);
        try enc.open(ui.Border.type_id, 0);
        try enc.f64Val(props.width.property_id, dot); try enc.f64Val(props.height.property_id, dot);
        try enc.str(props.corner_radius.property_id, dr_s);
        try enc.i64Val(props.vertical_alignment.property_id, @intFromEnum(ui.VerticalAlignment.center));
        try enc.str(props.background.property_id, std.mem.span(cp.CHIP_BG_HEX[@intCast(@mod(@divTrunc(idx, 8), 8))]));
        try enc.close();
        try enc.open(ui.TextBlock.type_id, 0);
        try enc.f64Val(props.font_size.property_id, pt.height * 0.26);
        try enc.str(props.foreground.property_id, "#FFFFFFFF");
        try enc.str(props.text.property_id, vb[0..3]);
        try enc.close();
        try enc.close(); try enc.close(); try enc.close();
    }
    try enc.close();
    const host = create(ui.Border.type_id);
    try enc.commit(ui.Object{ .handle = host });
    return host;
}

fn bindChatSlot(slot: *ChatSlotH, block_idx: i32, shown: i32) void {
    if (slot.kind == cp.CHAT_KIND_HEADING or slot.kind == cp.CHAT_KIND_PARAGRAPH or slot.kind == cp.CHAT_KIND_CODE) {
        const full = std.mem.span(cp.cp_chat_block_text(@mod(block_idx, cp.CHAT_TURN_LEN)));
        const sh_u: usize = if (shown < 0) 0 else @intCast(shown);
        var now: usize = if (sh_u >= full.len) full.len else @min(sh_u * cp.CHAT_TOKEN_CHARS, full.len);
        const turn = @divTrunc(block_idx, cp.CHAT_TURN_LEN);
        if (slot.last_turn == turn and slot.last_chars == now) return;
        slot.last_turn = turn; slot.last_chars = now;
        var buf: [1024]u8 = undefined;
        const p: usize = @intCast(if (slot.kind == cp.CHAT_KIND_CODE)
            cp.snprintf(&buf, buf.len, "// #%05d\n", @mod(turn, 100000))
        else
            cp.snprintf(&buf, buf.len, "#%05d ", @mod(turn, 100000)));
        if (p + now >= buf.len) now = buf.len - 1 - p;
        @memcpy(buf[p .. p + now], full[0..now]);
        setS(slot.text_obj, props.text.property_id, buf[0 .. p + now]);
    } else if (slot.kind == cp.CHAT_KIND_TABLE) {
        const count = std.math.clamp(shown, 0, 6);
        while (slot.table_shown > count) { slot.table_shown -= 1; remCh(slot.root, slot.table_rows[@intCast(slot.table_shown)]); }
        while (slot.table_shown < count) { addCh(slot.root, slot.table_rows[@intCast(slot.table_shown)]); slot.table_shown += 1; }
    }
}

const PatchworkScreen = struct {
    root: ui.Handle, clock: ui.Handle, pt: cp.CpPatchTiles, pw: f64, ph: f64,
    recolor_tiles: []ui.Handle, recolor_turn: cp.CpInTurn,
    cards_spec: cp.CpCardsSpec, cards_patch: ui.Handle, card_pool: []PatchCardH, card_placed: []i32, card_places: i32, card_moves: i32,
    reorder_wrap: ui.Handle, reorder_count: i32, reorder_swapped: i32,
    deep_numbers: []ui.Handle, deep_turn: cp.CpInTurn,
    scroll_stack: ui.Handle, scroll_rows: []ui.Handle, scroll_enc: ui.FrameEncoder,
    scroll_total: i32, scroll_visible: i32, scroll_last_first: i32,
    para_text: ui.Handle, para_buf: []u8, para_words: i32, para_changed: i32,
    pile_tiles: []ui.Handle, pile_count: i32, pile_opaque: i32,
    chat_status_tb: ui.Handle, chat_spinner_tilt: ui.Handle, chat_list_stack: ui.Handle, chat_scroller: ui.Handle,
    chat_slots: [cp.CHAT_TURN_LEN]ChatSlotH, chat_gif_bmps: [8]ui.Handle,
    chat_token_count: i32, chat_last_block: i32,
    use_signals: bool, sig_tbl: ?ui.SignalTable = null, slot_clock: i64 = -1, slot_spin: ui.Signal = undefined,

    fn build(sw: *const Swatches, cls: CustomClasses, tier: i32, use_signals: bool) !PatchworkScreen {
        var s: PatchworkScreen = undefined;
        s.use_signals = use_signals; s.card_moves = -1; s.reorder_swapped = -1; s.chat_last_block = -1;
        s.chat_token_count = 0; s.scroll_last_first = 0;
        s.sig_tbl = if (use_signals) try ui.SignalTable.init(64) else null;
        var tw: f64 = 0; var th: f64 = 0; cp.cp_wall_tier(tier, &tw, &th);
        const area_h = cp.WIN_HEIGHT - 56.0 - cp.WALL_CLOCK_HEIGHT;
        s.pw = @floor((cp.WIN_WIDTH - cp.CHAT_WIDTH) / cp.PW_PATCH_COLUMNS);
        s.ph = @floor(area_h / cp.PW_PATCH_ROWS);
        s.pt = cp.cp_pw_tiles(tw, th, s.pw, s.ph);
        const pad = s.pt.height * 0.06;
        const pt_count = s.pt.columns * s.pt.rows;

        s.clock = makeText(cp.WALL_CLOCK_TEXT, sw.white, false);
        setThick(s.clock, props.margin.property_id, 8, 0, 8, 0);
        setI(s.clock, props.vertical_alignment.property_id, @intFromEnum(ui.VerticalAlignment.center));
        setI(s.clock, props.grid_row.property_id, 1);
        const patches = create(ui.Canvas.type_id);

        // 0. Still
        const p0 = makePatchBox(s.pw, s.ph);
        var i: i32 = 0;
        while (i < pt_count) : (i += 1) {
            const t = makeTile(sw, s.pt.width, s.pt.height, s.pt.height, pad, sw.palette[@intCast(@mod(i, 8))], i, false);
            setF(t.border, props.canvas_left.property_id, cp.PW_GAP + @as(f64, @floatFromInt(@mod(i, s.pt.columns))) * (s.pt.width + cp.PW_GAP));
            setF(t.border, props.canvas_top.property_id, cp.PW_GAP + @as(f64, @floatFromInt(@divTrunc(i, s.pt.columns))) * (s.pt.height + cp.PW_GAP));
            addCh(p0, t.border); rel(t.border);
        }
        setF(p0, props.canvas_left.property_id, 0); setF(p0, props.canvas_top.property_id, 0); addCh(patches, p0); rel(p0);

        // 1. Charts
        const p1 = makePatchBox(s.pw, s.ph);
        const chc = @max(@divTrunc(s.pt.columns, 2), 1);
        const chr = @max(@divTrunc(s.pt.rows, 2), 1);
        const chw = 2.0 * s.pt.width + cp.PW_GAP; const chh = 2.0 * s.pt.height + cp.PW_GAP;
        const step = chw / @as(f64, @floatFromInt(cp.PW_CHART_POINTS - 1));
        const ci = try alloc.create(ChartsInst);
        ci.geoms = try alloc.alloc(ui.Handle, @intCast(chc * chr));
        ci.pens = try alloc.alloc(i64, @intCast(chc * chr));
        for (0..@intCast(chc * chr)) |idx_u| {
            const idx: i32 = @intCast(idx_u);
            const ox = cp.PW_GAP + @as(f64, @floatFromInt(@mod(idx, chc))) * (chw + cp.PW_GAP);
            const oy = cp.PW_GAP + @as(f64, @floatFromInt(@divTrunc(idx, chc))) * (chh + cp.PW_GAP);
            const pb = try draw.path_begin(ui.constants.FERRO_FILL_NONZERO);
            for (0..cp.PW_CHART_POINTS) |pt_i| {
                const px = ox + @as(f64, @floatFromInt(pt_i)) * step;
                const py = oy + chh * (1.0 - cp.cp_chart_value(idx, @intCast(pt_i)));
                if (pt_i == 0) _ = try draw.path_figure(pb, px, py, false)
                else _ = try draw.path_line_to(pb, px, py);
            }
            _ = try draw.path_end_figure(pb, false);
            ci.geoms[idx_u] = try draw.path_finish(pb);
            ci.pens[idx_u] = sw.draw_chart_pens[idx_u % 8];
        }
        const ch_obj = create(cls.charts_cls); setF(ch_obj, props.width.property_id, s.pw); setF(ch_obj, props.height.property_id, s.ph);
        chk(try ctrl.object_set_data(ch_obj, ci, null));
        addCh(p1, ch_obj); rel(ch_obj); setF(p1, props.canvas_left.property_id, s.pw); setF(p1, props.canvas_top.property_id, 0); addCh(patches, p1); rel(p1);

        // 2. Recolor
        const p2 = makePatchBox(s.pw, s.ph);
        s.recolor_turn = .{ .columns = s.pt.columns, .rows = s.pt.rows };
        s.recolor_tiles = try alloc.alloc(ui.Handle, @intCast(pt_count));
        i = 0;
        while (i < pt_count) : (i += 1) {
            const cidx = @mod(i + cp.cp_inturn_step(s.recolor_turn, i, 0), 8);
            const t = makeTile(sw, s.pt.width, s.pt.height, s.pt.height, pad, sw.palette[@intCast(cidx)], i, false);
            setF(t.border, props.canvas_left.property_id, cp.PW_GAP + @as(f64, @floatFromInt(@mod(i, s.pt.columns))) * (s.pt.width + cp.PW_GAP));
            setF(t.border, props.canvas_top.property_id, cp.PW_GAP + @as(f64, @floatFromInt(@divTrunc(i, s.pt.columns))) * (s.pt.height + cp.PW_GAP));
            addCh(p2, t.border); s.recolor_tiles[@intCast(i)] = t.border;
        }
        setF(p2, props.canvas_left.property_id, s.pw * 2.0); setF(p2, props.canvas_top.property_id, 0); addCh(patches, p2); rel(p2);

        // 3. Cards
        s.cards_patch = makePatchBox(s.pw, s.ph);
        s.cards_spec = cp.cp_cards_spec(s.pt.columns, s.pt.rows, s.pt.height, s.ph);
        s.card_places = s.cards_spec.slots + 1;
        s.card_pool = try alloc.alloc(PatchCardH, @intCast(s.card_places));
        s.card_placed = try alloc.alloc(i32, @intCast(s.card_places));
        for (s.card_pool, 0..) |*pc, idx_u| {
            s.card_placed[idx_u] = -1; pc.id = -1; pc.attached = false;
            pc.title = makeText(s.pt.height * 0.30, sw.white, true);
            pc.header = create(ui.Border.type_id);
            setF(pc.header, props.width.property_id, cp.cp_reorder_width(s.cards_spec.columns, s.pt.width));
            setF(pc.header, props.height.property_id, s.pt.height);
            setCorner(pc.header, cp.WALL_CORNER); setThick(pc.header, props.padding.property_id, pad, pad, pad, pad);
            setB(pc.header, props.clip_to_bounds.property_id, true); addCh(pc.header, pc.title);
            pc.root = create(ui.StackPanel.type_id); setF(pc.root, props.spacing.property_id, cp.PW_GAP);
            setThick(pc.root, props.margin.property_id, cp.PW_GAP, 0, cp.PW_GAP, 0);
            pc.shift = create(ui.TranslateTransform.type_id); setH(pc.root, props.render_transform.property_id, pc.shift);
            addCh(pc.root, pc.header);
            pc.tiles = try alloc.alloc(TileH, @intCast(s.cards_spec.columns * s.cards_spec.rows));
            var ti: usize = 0;
            var rr: i32 = 0;
            while (rr < s.cards_spec.rows) : (rr += 1) {
                const line = create(ui.StackPanel.type_id);
                setI(line, props.orientation.property_id, @intFromEnum(ui.Orientation.horizontal));
                setF(line, props.spacing.property_id, cp.PW_GAP);
                var cc: i32 = 0;
                while (cc < s.cards_spec.columns) : (cc += 1) {
                    const th_item = makeTile(sw, s.pt.width, s.pt.height, s.pt.height, pad, 0, -1, true);
                    addCh(line, th_item.border); pc.tiles[ti] = th_item; ti += 1;
                }
                addCh(pc.root, line); rel(line);
            }
        }
        setF(s.cards_patch, props.canvas_left.property_id, 0); setF(s.cards_patch, props.canvas_top.property_id, s.ph); addCh(patches, s.cards_patch);

        // 4. Reorder
        const p4 = makePatchBox(s.pw, s.ph);
        s.reorder_count = cp.cp_reorder_count(pt_count);
        s.reorder_wrap = create(ui.WrapPanel.type_id);
        setF(s.reorder_wrap, props.item_spacing.property_id, cp.PW_GAP); setF(s.reorder_wrap, props.line_spacing.property_id, cp.PW_GAP);
        i = 0;
        while (i < s.reorder_count) : (i += 1) {
            const t = makeTile(sw, cp.cp_reorder_width(cp.cp_reorder_units(i), s.pt.width), s.pt.height, s.pt.height, pad, sw.palette[@intCast(@mod(i, 8))], i, false);
            addCh(s.reorder_wrap, t.border); rel(t.border);
        }
        const rf = create(ui.Border.type_id); setF(rf, props.width.property_id, s.pw); setF(rf, props.height.property_id, s.ph);
        setThick(rf, props.padding.property_id, cp.PW_GAP, cp.PW_GAP, cp.PW_GAP, cp.PW_GAP);
        addCh(rf, s.reorder_wrap); addCh(p4, rf); rel(rf);
        setF(p4, props.canvas_left.property_id, s.pw); setF(p4, props.canvas_top.property_id, s.ph); addCh(patches, p4); rel(p4);

        // 5. Deep
        const p5 = makePatchBox(s.pw, s.ph);
        s.deep_turn = .{ .columns = chc, .rows = chr };
        s.deep_numbers = try alloc.alloc(ui.Handle, @intCast(chc * chr));
        i = 0;
        while (i < chc * chr) : (i += 1) {
            const num = makeText(s.pt.height * 0.30, sw.white, true);
            var db: [8]u8 = undefined;
            const dn = cp.snprintf(&db, db.len, "%03d", @mod(i * 7 + cp.cp_inturn_step(s.deep_turn, i, 0), 1000));
            setS(num, props.text.property_id, db[0..@intCast(dn)]);
            var inner = num;
            var lv: i32 = cp.PW_DEPTH - 1;
            while (lv >= 0) : (lv -= 1) {
                const nest = create(ui.Border.type_id);
                setH(nest, props.background.property_id, sw.palette[@intCast(@mod(i + lv, 8))]);
                setThick(nest, props.padding.property_id, pad, pad, pad, pad);
                addCh(nest, inner); if (inner != num) rel(inner);
                inner = nest;
            }
            setF(inner, props.width.property_id, chw); setF(inner, props.height.property_id, chh);
            setF(inner, props.canvas_left.property_id, cp.PW_GAP + @as(f64, @floatFromInt(@mod(i, chc))) * (chw + cp.PW_GAP));
            setF(inner, props.canvas_top.property_id, cp.PW_GAP + @as(f64, @floatFromInt(@divTrunc(i, chc))) * (chh + cp.PW_GAP));
            addCh(p5, inner); rel(inner); s.deep_numbers[@intCast(i)] = num;
        }
        setF(p5, props.canvas_left.property_id, s.pw * 2.0); setF(p5, props.canvas_top.property_id, s.ph); addCh(patches, p5); rel(p5);

        // 6. Scroll (batched FrameEncoder)
        const p6 = makePatchBox(s.pw, s.ph);
        s.scroll_total = cp.cp_scroll_rows(s.pt.columns); s.scroll_visible = s.pt.rows;
        s.scroll_stack = create(ui.StackPanel.type_id); setThick(s.scroll_stack, props.margin.property_id, 0, cp.PW_GAP, 0, 0);
        s.scroll_enc = ui.FrameEncoder.init(alloc);
        s.scroll_rows = try alloc.alloc(ui.Handle, @intCast(s.scroll_visible));
        for (s.scroll_rows, 0..) |*slot, r_u| {
            slot.* = try makeScrollRowBatched(&s.scroll_enc, s.pt, @intCast(r_u));
            addCh(s.scroll_stack, slot.*);
        }
        addCh(p6, s.scroll_stack); setF(p6, props.canvas_left.property_id, 0); setF(p6, props.canvas_top.property_id, s.ph * 2.0); addCh(patches, p6); rel(p6);

        // 7. Paragraph
        const p7 = makePatchBox(s.pw, s.ph);
        s.para_words = pt_count * 3; s.para_changed = cp.cp_para_changed(0, s.para_words);
        const plen: usize = if (s.para_words > 0) @intCast(s.para_words * 6 - 1) else 0;
        s.para_buf = try alloc.alloc(u8, plen);
        @memset(s.para_buf, ' ');
        var w_i: i32 = 0;
        while (w_i < s.para_words) : (w_i += 1) cp.cp_para_patch(s.para_buf.ptr, w_i, if (w_i == s.para_changed) 0 else w_i);
        s.para_text = makeText(s.pt.height * 0.30, sw.white, false);
        setF(s.para_text, props.line_height.property_id, s.pt.height * 0.30 * 1.4);
        setF(s.para_text, props.width.property_id, s.pw - 2.0 * cp.PW_GAP);
        setI(s.para_text, props.text_wrapping.property_id, @intFromEnum(ui.TextWrapping.wrap));
        setF(s.para_text, props.canvas_left.property_id, cp.PW_GAP); setF(s.para_text, props.canvas_top.property_id, cp.PW_GAP);
        setS(s.para_text, props.text.property_id, s.para_buf);
        addCh(p7, s.para_text); setF(p7, props.canvas_left.property_id, s.pw); setF(p7, props.canvas_top.property_id, s.ph * 2.0); addCh(patches, p7); rel(p7);

        // 8. Pile
        const p8 = makePatchBox(s.pw, s.ph);
        const pic = @max(s.pt.columns - 1, 1); const pir = @max(s.pt.rows - 1, 1);
        s.pile_count = pic * pir;
        s.pile_tiles = try alloc.alloc(ui.Handle, @intCast(s.pile_count));
        i = 0;
        while (i < s.pile_count) : (i += 1) {
            const t = makeTile(sw, chw, chh, s.pt.height, 0.0, sw.pile_trans[@intCast(@mod(i, 8))], i, false);
            setF(t.border, props.canvas_left.property_id, cp.PW_GAP + @as(f64, @floatFromInt(@mod(i, pic))) * (s.pt.width + cp.PW_GAP));
            setF(t.border, props.canvas_top.property_id, cp.PW_GAP + @as(f64, @floatFromInt(@divTrunc(i, pic))) * (s.pt.height + cp.PW_GAP));
            addCh(p8, t.border); s.pile_tiles[@intCast(i)] = t.border;
        }
        s.pile_opaque = 0; setH(s.pile_tiles[0], props.background.property_id, sw.pile_opaque);
        setF(p8, props.canvas_left.property_id, s.pw * 2.0); setF(p8, props.canvas_top.property_id, s.ph * 2.0); addCh(patches, p8); rel(p8);

        // 9. Chat pane
        var gpx: [32 * 32 * 4]u8 = undefined;
        for (0..8) |f| {
            cp.cp_gif_frame_rgba(@intCast(f), &gpx);
            const bmp = try ui.Bitmap.fromPixels(32, 32, &gpx, 128, ui.pixel_rgba8888, ui.alpha_opaque);
            s.chat_gif_bmps[f] = bmp.handle;
        }
        s.chat_list_stack = create(ui.StackPanel.type_id); setThick(s.chat_list_stack, props.margin.property_id, 8, 8, 8, 0);
        for (&s.chat_slots, 0..) |*cs, idx_u| {
            cs.kind = cp.cp_chat_block_kind(@intCast(idx_u)); cs.last_turn = -1; cs.last_chars = 999999; cs.table_shown = 0;
            cs.text_obj = 0; cs.gif_obj = 0;
            if (cs.kind == cp.CHAT_KIND_USER) {
                const tb = makeText(cp.CHAT_TEXT, sw.white, false); setCStr(tb, props.text.property_id, cp.cp_chat_block_text(@intCast(idx_u)));
                setF(tb, props.line_height.property_id, cp.CHAT_TEXT * 1.4); setI(tb, props.text_wrapping.property_id, @intFromEnum(ui.TextWrapping.wrap));
                const b = create(ui.Border.type_id); setH(b, props.background.property_id, sw.chat_user);
                setCorner(b, 10); setThick(b, props.padding.property_id, 10, 6, 10, 6);
                setI(b, props.horizontal_alignment.property_id, @intFromEnum(ui.HorizontalAlignment.right));
                setThick(b, props.margin.property_id, 0, 0, 0, 8); addCh(b, tb); cs.root = b; cs.text_obj = tb;
            } else if (cs.kind == cp.CHAT_KIND_HEADING or cs.kind == cp.CHAT_KIND_PARAGRAPH) {
                const sz: f64 = if (cs.kind == cp.CHAT_KIND_HEADING) cp.CHAT_HEADING_TEXT else cp.CHAT_TEXT;
                const tb = makeText(sz, sw.white, cs.kind == cp.CHAT_KIND_HEADING);
                setF(tb, props.line_height.property_id, sz * 1.4); setI(tb, props.text_wrapping.property_id, @intFromEnum(ui.TextWrapping.wrap));
                setThick(tb, props.margin.property_id, 0, 0, 0, 8); cs.root = tb; cs.text_obj = tb;
            } else if (cs.kind == cp.CHAT_KIND_CODE) {
                const tb = makeText(cp.CHAT_CODE_TEXT, sw.white, false);
                setF(tb, props.line_height.property_id, cp.CHAT_CODE_TEXT * 1.4); setI(tb, props.text_wrapping.property_id, @intFromEnum(ui.TextWrapping.wrap));
                const b = create(ui.Border.type_id); setH(b, props.background.property_id, sw.chat_panel);
                setCorner(b, 6); setThick(b, props.padding.property_id, 8, 8, 8, 8); setThick(b, props.margin.property_id, 0, 0, 0, 8);
                addCh(b, tb); cs.root = b; cs.text_obj = tb;
            } else if (cs.kind == cp.CHAT_KIND_GIF) {
                const img = create(ui.Image.type_id); setF(img, props.width.property_id, cp.CHAT_GIF_SIZE); setF(img, props.height.property_id, cp.CHAT_GIF_SIZE);
                setH(img, props.source.property_id, s.chat_gif_bmps[0]); setThick(img, props.margin.property_id, 0, 0, 0, 8);
                cs.root = img; cs.gif_obj = img;
            } else if (cs.kind == cp.CHAT_KIND_BUTTONS) {
                const bl = [3][]const u8{ "Apply", "Show diff", "Dismiss" };
                const row = create(ui.StackPanel.type_id); setI(row, props.orientation.property_id, @intFromEnum(ui.Orientation.horizontal));
                setF(row, props.spacing.property_id, 6.0); setThick(row, props.margin.property_id, 0, 0, 0, 8);
                for (bl) |lbl| { const btn = create(ui.Button.type_id); setS(btn, props.content.property_id, lbl); addCh(row, btn); rel(btn); }
                cs.root = row;
            } else {
                const st = create(ui.StackPanel.type_id); setThick(st, props.margin.property_id, 0, 0, 0, 8);
                for (0..6) |r| {
                    const line = create(ui.Grid.type_id); setS(line, p_col_defs, "*,*,*,*");
                    for (0..4) |cc| {
                        const cell = makeText(cp.CHAT_CODE_TEXT, sw.white, r == 0);
                        setCStr(cell, props.text.property_id, cp.TABLE_CELLS[r][cc]);
                        setF(cell, props.line_height.property_id, cp.CHAT_CODE_TEXT * 1.4);
                        setI(cell, props.grid_column.property_id, @intCast(cc)); addCh(line, cell); rel(cell);
                    }
                    const b = create(ui.Border.type_id);
                    if (r == 0 or (r % 2) == 1) setH(b, props.background.property_id, sw.chat_panel);
                    setThick(b, props.padding.property_id, 6, 3, 6, 3); addCh(b, line); rel(line);
                    cs.table_rows[r] = b;
                }
                cs.root = st;
            }
        }
        s.chat_scroller = create(ui.ScrollViewer.type_id);
        setI(s.chat_scroller, props.vertical_scroll_bar_visibility.property_id, @intFromEnum(ui.ScrollBarVisibility.hidden));
        setI(s.chat_scroller, props.horizontal_scroll_bar_visibility.property_id, @intFromEnum(ui.ScrollBarVisibility.disabled));
        addCh(s.chat_scroller, s.chat_list_stack);
        s.chat_spinner_tilt = create(ui.RotateTransform.type_id);
        const sp = create(ui.Border.type_id); setF(sp, props.width.property_id, cp.CHAT_SPINNER_SIZE); setF(sp, props.height.property_id, cp.CHAT_SPINNER_SIZE);
        setCorner(sp, cp.CHAT_SPINNER_SIZE * 0.5); setH(sp, props.border_brush.property_id, sw.palette[5]);
        setThick(sp, props.border_thickness.property_id, 2.5, 2.5, 2.5, 2.5); setH(sp, props.render_transform.property_id, s.chat_spinner_tilt);
        s.chat_status_tb = makeText(cp.CHAT_TEXT, sw.white, false); setF(s.chat_status_tb, props.line_height.property_id, cp.CHAT_TEXT * 1.4);
        const sline = create(ui.StackPanel.type_id); setI(sline, props.orientation.property_id, @intFromEnum(ui.Orientation.horizontal));
        setF(sline, props.spacing.property_id, 6.0); setThick(sline, props.margin.property_id, 8, 0, 8, 0);
        setI(sline, props.vertical_alignment.property_id, @intFromEnum(ui.VerticalAlignment.center));
        addCh(sline, sp); addCh(sline, s.chat_status_tb); rel(sp);
        const sbar = create(ui.Border.type_id); setH(sbar, props.background.property_id, sw.chat_panel);
        setI(sbar, props.grid_row.property_id, 1); addCh(sbar, sline); rel(sline);
        const croot = create(ui.Grid.type_id); setF(croot, props.width.property_id, cp.CHAT_WIDTH);
        setH(croot, props.background.property_id, sw.chat_bg); setS(croot, p_row_defs, "*,28");
        setI(croot, props.grid_column.property_id, 1); addCh(croot, s.chat_scroller); addCh(croot, sbar); rel(sbar);
        const body = create(ui.Grid.type_id); setS(body, p_col_defs, "*,320"); setI(body, props.grid_row.property_id, 2);
        addCh(body, patches); addCh(body, croot); rel(patches); rel(croot);
        s.root = create(ui.Grid.type_id); setH(s.root, props.background.property_id, sw.wall_bg); setS(s.root, p_row_defs, "56,24,*");
        const top = makeTopBar(sw, "Patchwork");
        addCh(s.root, top); addCh(s.root, s.clock); addCh(s.root, body); rel(top); rel(body);
        if (s.sig_tbl) |tbl| {
            s.slot_clock = try sigs.signal_new(ui.constants.FERRO_SIGNAL_TEXT);
            s.slot_spin = try tbl.createF64(0.0);
            _ = try sigs.signal_bind(s.slot_clock, s.clock, props.text.property_id);
            _ = try s.slot_spin.bind(ui.Object{ .handle = s.chat_spinner_tilt }, props.angle.property_id);
        }
        try s.onFrame(sw, 0);
        return s;
    }

    fn onFrame(s: *PatchworkScreen, sw: *const Swatches, frame: i32) !void {
        var buf: [64]u8 = undefined;
        const n = cp.snprintf(&buf, buf.len, "frame %06d", frame);
        const spin = @as(f64, @floatFromInt(frame)) * cp.CHAT_SPIN_DEGREES;
        if (s.use_signals) {
            chk(try sigs.signal_set_str(s.slot_clock, @ptrCast(&buf), @intCast(n)));
            s.slot_spin.setF64(spin);
        } else {
            setS(s.clock, props.text.property_id, buf[0..@intCast(n)]);
            setF(s.chat_spinner_tilt, props.angle.property_id, spin);
        }

        const rf = cp.cp_inturn_changed_row(s.recolor_turn, frame) * s.pt.columns;
        var idx = rf;
        while (idx < rf + s.pt.columns) : (idx += 1) {
            const ci = @mod(idx + cp.cp_inturn_step(s.recolor_turn, idx, frame), 8);
            setH(s.recolor_tiles[@intCast(idx)], props.background.property_id, sw.palette[@intCast(ci)]);
        }

        const moves = @divTrunc(frame, cp.PW_CARD_FRAMES);
        if (moves != s.card_moves) {
            s.card_moves = moves;
            const begun = moves * cp.PW_CARD_FRAMES;
            var wanted: [64]i32 = undefined;
            for (0..@intCast(s.card_places)) |p| {
                var wid: i32 = -1; var top: f64 = 0;
                wanted[p] = if (cp.cp_cards_place(s.cards_spec, @intCast(p), begun, &wid, &top)) wid else -1;
            }
            for (s.card_pool) |*pc| {
                if (!pc.attached) continue;
                var keep = false;
                for (0..@intCast(s.card_places)) |p| if (wanted[p] == pc.id) { keep = true; };
                if (!keep) { remCh(s.cards_patch, pc.root); pc.attached = false; pc.id = -1; }
            }
            const total_t = s.cards_spec.columns * s.cards_spec.rows;
            for (0..@intCast(s.card_places)) |p| {
                const wid = wanted[p];
                if (wid < 0) { s.card_placed[p] = -1; continue; }
                var found: i32 = -1;
                for (s.card_pool, 0..) |*pc, pi| if (pc.attached and pc.id == wid) { found = @intCast(pi); break; };
                if (found < 0) {
                    for (s.card_pool, 0..) |*pc, pi| if (!pc.attached) { found = @intCast(pi); break; };
                    if (found >= 0) {
                        const pc = &s.card_pool[@intCast(found)];
                        pc.id = wid;
                        setH(pc.header, props.background.property_id, sw.gradient_end[@intCast(@mod(wid, 8))]);
                        const tn = cp.snprintf(&buf, buf.len, "Group %05d", @mod(wid, 100000));
                        setS(pc.title, props.text.property_id, buf[0..@intCast(tn)]);
                        for (pc.tiles, 0..) |th_item, i_u| {
                            const tidx: i32 = @intCast(@mod(@as(i64, wid) * total_t + @as(i64, @intCast(i_u)), 100000));
                            bindTile(sw, th_item, tidx, sw.palette[@intCast(@mod(tidx, 8))]);
                        }
                        addCh(s.cards_patch, pc.root); pc.attached = true;
                    }
                }
                if (found >= 0) setI(s.card_pool[@intCast(found)].root, props.z_index.property_id, @intCast(p));
                s.card_placed[p] = found;
            }
        }
        for (0..@intCast(s.card_places)) |p| {
            const pi = s.card_placed[p];
            if (pi >= 0) {
                var wid: i32 = 0; var top: f64 = 0;
                if (!cp.cp_cards_place(s.cards_spec, @intCast(p), frame, &wid, &top)) top = -s.cards_spec.height;
                setF(s.card_pool[@intCast(pi)].shift, props.y.property_id, top);
            }
        }

        if (s.reorder_count >= 2) {
            const swap = cp.cp_reorder_swap(frame, s.reorder_count);
            const prev = s.reorder_swapped;
            if (swap != prev) {
                if (prev >= 0) chk(try ctrl.panel_move_child(s.reorder_wrap, prev, prev + 1));
                chk(try ctrl.panel_move_child(s.reorder_wrap, swap, swap + 1));
                s.reorder_swapped = swap;
            }
        }

        const df = cp.cp_inturn_changed_row(s.deep_turn, frame) * s.deep_turn.columns;
        idx = df;
        while (idx < df + s.deep_turn.columns) : (idx += 1) {
            const num = @mod(idx * 7 + cp.cp_inturn_step(s.deep_turn, idx, frame), 1000);
            const dn = cp.snprintf(&buf, buf.len, "%03d", num);
            setS(s.deep_numbers[@intCast(idx)], props.text.property_id, buf[0..@intCast(dn)]);
        }

        const first = cp.cp_scroll_first(frame, s.scroll_total, s.scroll_visible);
        if (first != s.scroll_last_first) {
            if (first == s.scroll_last_first + 1 and s.scroll_visible > 0) {
                const old = s.scroll_rows[0];
                ui.FrameEncoder.clear(ui.Object{ .handle = old }) catch {};
                remCh(s.scroll_stack, old); rel(old);
                const sv: usize = @intCast(s.scroll_visible);
                for (0..sv - 1) |r| s.scroll_rows[r] = s.scroll_rows[r + 1];
                const nr = try makeScrollRowBatched(&s.scroll_enc, s.pt, first + s.scroll_visible - 1);
                addCh(s.scroll_stack, nr); s.scroll_rows[sv - 1] = nr;
            } else {
                for (s.scroll_rows) |old| { ui.FrameEncoder.clear(ui.Object{ .handle = old }) catch {}; remCh(s.scroll_stack, old); rel(old); }
                for (s.scroll_rows, 0..) |*slot, r| {
                    slot.* = try makeScrollRowBatched(&s.scroll_enc, s.pt, first + @as(i32, @intCast(r)));
                    addCh(s.scroll_stack, slot.*);
                }
            }
            s.scroll_last_first = first;
        }

        cp.cp_para_patch(s.para_buf.ptr, s.para_changed, s.para_changed);
        s.para_changed = cp.cp_para_changed(frame, s.para_words);
        cp.cp_para_patch(s.para_buf.ptr, s.para_changed, @mod(frame, 100000));
        setS(s.para_text, props.text.property_id, s.para_buf);

        setH(s.pile_tiles[@intCast(s.pile_opaque)], props.background.property_id, sw.pile_trans[@intCast(@mod(s.pile_opaque, 8))]);
        s.pile_opaque = @intCast(@mod(@as(i64, frame) * cp.PW_JUMP, s.pile_count));
        setH(s.pile_tiles[@intCast(s.pile_opaque)], props.background.property_id, sw.pile_opaque);

        const gidx: usize = @intCast(@mod(@divTrunc(frame, cp.CHAT_GIF_HOLD), 8));
        setH(s.chat_slots[11].gif_obj, props.source.property_id, s.chat_gif_bmps[gidx]);
        s.chat_token_count += cp.CHAT_TOKENS_PER_FRAME;
        const arr = cp.cp_chat_token_after(s.chat_token_count);
        const sn = cp.snprintf(&buf, buf.len, "%s... (%06d tokens)", cp.cp_chat_doing(@mod(arr.block, cp.CHAT_TURN_LEN)), @mod(arr.count, 1000000));
        setS(s.chat_status_tb, props.text.property_id, buf[0..@intCast(sn)]);
        const before = s.chat_last_block;
        s.chat_last_block = arr.block;
        if (before >= 0 and before != arr.block) bindChatSlot(&s.chat_slots[@intCast(@mod(before, cp.CHAT_TURN_LEN))], before, 999999);
        if (arr.block < cp.CHAT_TURN_LEN and arr.block > before) {
            var b = before + 1;
            while (b <= arr.block and b < cp.CHAT_TURN_LEN) : (b += 1) addCh(s.chat_list_stack, s.chat_slots[@intCast(b)].root);
        }
        bindChatSlot(&s.chat_slots[@intCast(@mod(arr.block, cp.CHAT_TURN_LEN))], arr.block, arr.shown);
        setS(s.chat_scroller, props.offset.property_id, "0,100000");

        if (s.sig_tbl) |tbl| _ = try tbl.apply();
    }
};

fn envStr(k: [*:0]const u8, def: []const u8) []const u8 {
    const p = cp.getenv(k) orelse return def;
    const s = std.mem.span(p);
    return if (s.len > 0) s else def;
}
fn envInt(k: [*:0]const u8, def: i32) i32 {
    const p = cp.getenv(k) orelse return def;
    return if (p[0] != 0) cp.atoi(p) else def;
}
fn envF64(k: [*:0]const u8, def: f64) f64 {
    const p = cp.getenv(k) orelse return def;
    return if (p[0] != 0) cp.atof(p) else def;
}

const OverTimeStats = struct {
    mean_ms: f64 = 0, p50_ms: f64 = 0, p95_ms: f64 = 0, p99_ms: f64 = 0, max_ms: f64 = 0,
    worst_window_ms: f64 = 0, drift_ratio: f64 = 1.0, spike_pct: f64 = 0, spike_count: u64 = 0,
};

fn computeOverTime(samples: []const f64) !OverTimeStats {
    var st = OverTimeStats{};
    if (samples.len == 0) return st;
    const sorted = try alloc.dupe(f64, samples);
    defer alloc.free(sorted);
    var total: f64 = 0.0;
    for (samples) |v| total += v;
    std.mem.sort(f64, sorted, {}, std.sort.asc(f64));
    const n = samples.len;
    st.mean_ms = total / @as(f64, @floatFromInt(n));
    st.p50_ms = sorted[n / 2];
    const idx95: usize = @min(@as(usize, @intFromFloat(@ceil(@as(f64, @floatFromInt(n - 1)) * 0.95))), n - 1);
    const idx99: usize = @min(@as(usize, @intFromFloat(@ceil(@as(f64, @floatFromInt(n - 1)) * 0.99))), n - 1);
    st.p95_ms = sorted[idx95];
    st.p99_ms = sorted[idx99];
    st.max_ms = sorted[n - 1];

    const win: usize = @min(@as(usize, cp.ROLLING_WINDOW), n);
    var wsum: f64 = 0.0;
    for (0..win) |i| wsum += samples[i];
    var worst = wsum / @as(f64, @floatFromInt(win));
    for (win..n) |i| {
        wsum += samples[i] - samples[i - win];
        const m = wsum / @as(f64, @floatFromInt(win));
        if (m > worst) worst = m;
    }
    st.worst_window_ms = worst;

    const q: usize = @max(n / 4, 1);
    var esum: f64 = 0.0; var lsum: f64 = 0.0;
    for (0..q) |i| { esum += samples[i]; lsum += samples[n - q + i]; }
    const early = esum / @as(f64, @floatFromInt(q));
    const late = lsum / @as(f64, @floatFromInt(q));
    st.drift_ratio = if (early > 1e-6) late / early else 1.0;

    const thresh = @max(st.p50_ms * 2.0, st.p50_ms + 4.0);
    var spikes: u64 = 0;
    for (samples) |v| if (v > thresh) { spikes += 1; };
    st.spike_count = spikes;
    st.spike_pct = @as(f64, @floatFromInt(spikes)) * 100.0 / @as(f64, @floatFromInt(n));
    return st;
}

fn printGate(bench: [*:0]const u8, mode: [*:0]const u8, scale: f64, warmup: i32, frames: i32, setup_ms: f64,
             mut_s: []const f64, eng_s: []const f64, wall_s: []const f64, rendered: i64, live_handles: i64) !void {
    const ms = try computeOverTime(mut_s);
    const es = try computeOverTime(eng_s);
    const ws = try computeOverTime(wall_s);
    const fps = if (ws.mean_ms > 1e-6) 1000.0 / ws.mean_ms else 0.0;
    _ = cp.printf("ZIG_GATE {\"bench\":\"%s\",\"mode\":\"%s\",\"frames\":%d,\"warmup\":%d,\"scale\":%.1f," ++
        "\"setup_ms\":%.2f,\"mutate_ms_per_frame\":%.4f,\"engine_ms_per_frame\":%.4f,\"wall_ms_per_frame\":%.4f," ++
        "\"fps\":%.1f,\"rendered\":%lld,\"live_handles\":%lld,\"wall_p50_ms\":%.4f,\"wall_p95_ms\":%.4f," ++
        "\"wall_p99_ms\":%.4f,\"wall_max_ms\":%.4f,\"mutate_p95_ms\":%.4f,\"engine_p95_ms\":%.4f," ++
        "\"worst_window_ms\":%.4f,\"drift_ratio\":%.4f,\"spike_count\":%llu,\"spike_pct\":%.2f}\n",
        bench, mode, @as(c_int, @intCast(frames)), @as(c_int, @intCast(warmup)), scale,
        setup_ms, ms.mean_ms, es.mean_ms, ws.mean_ms, fps,
        @as(c_longlong, @intCast(rendered)), @as(c_longlong, @intCast(live_handles)),
        ws.p50_ms, ws.p95_ms, ws.p99_ms, ws.max_ms, ms.p95_ms, es.p95_ms,
        ws.worst_window_ms, ws.drift_ratio, @as(c_ulonglong, @intCast(ws.spike_count)), ws.spike_pct);
}

pub fn main() !void {
    const scenario = envStr("PERF_SCENARIO", "gauntlet");
    const def_tier: i32 = if (std.mem.eql(u8, scenario, "wall")) 20 else if (std.mem.eql(u8, scenario, "patchwork")) 17 else 16;
    const tier = envInt("PERF_TIER", def_tier);
    const mode = envStr("PERF_MODE", "direct");
    const use_signals = std.mem.eql(u8, mode, "signals");
    const warmup = envInt("GATE_WARMUP", 60);
    const frames = envInt("GATE_FRAMES", 240);
    const scale = envF64("GATE_SCALE", 2.0);
    const capture_path = cp.getenv("PERF_CAPTURE_PATH");

    chk(try hl.headless_init(ui.constants.FERRO_THEME_LIGHT, 0));
    p_row_defs = c.ferro_property_id("RowDefinitions", 14);
    p_col_defs = c.ferro_property_id("ColumnDefinitions", 17);
    p_text_trimming = c.ferro_property_id("TextTrimming", 12);
    const sw = try Swatches.init();
    const cls = try registerClasses();

    const window = create(ui.Window.type_id);
    const t_setup0 = nowNs();
    const mut_s = try alloc.alloc(f64, @intCast(frames));
    const eng_s = try alloc.alloc(f64, @intCast(frames));
    const wall_s = try alloc.alloc(f64, @intCast(frames));
    var rendered_before: i64 = 0; var rendered_after: i64 = 0; var setup_ms: f64 = 0;

    if (std.mem.eql(u8, scenario, "wall")) {
        var scr = try WallScreen.build(&sw, tier, use_signals);
        setH(window, props.content.property_id, scr.root); chk(c.ferro_show(window));
        chk(try hl.headless_resize(window, cp.WIN_WIDTH, cp.WIN_HEIGHT, scale));
        _ = try hl.headless_render(window);
        setup_ms = @as(f64, @floatFromInt(nowNs() - t_setup0)) / 1e6;
        var k: i32 = 1; while (k <= warmup) : (k += 1) { scr.onFrame(k); _ = try hl.headless_render(window); }
        rendered_before = try hl.headless_render(window);
        for (0..@intCast(frames)) |i| {
            const t0 = nowNs(); scr.onFrame(warmup + 1 + @as(i32, @intCast(i)));
            const t1 = nowNs(); rendered_after = try hl.headless_render(window);
            const t2 = nowNs();
            mut_s[i] = @as(f64, @floatFromInt(t1 - t0)) / 1e6;
            eng_s[i] = @as(f64, @floatFromInt(t2 - t1)) / 1e6;
            wall_s[i] = @as(f64, @floatFromInt(t2 - t0)) / 1e6;
        }
    } else if (std.mem.eql(u8, scenario, "patchwork")) {
        var scr = try PatchworkScreen.build(&sw, cls, tier, use_signals);
        setH(window, props.content.property_id, scr.root); chk(c.ferro_show(window));
        chk(try hl.headless_resize(window, cp.WIN_WIDTH, cp.WIN_HEIGHT, scale));
        _ = try hl.headless_render(window);
        setup_ms = @as(f64, @floatFromInt(nowNs() - t_setup0)) / 1e6;
        var k: i32 = 1; while (k <= warmup) : (k += 1) { try scr.onFrame(&sw, k); _ = try hl.headless_render(window); }
        rendered_before = try hl.headless_render(window);
        for (0..@intCast(frames)) |i| {
            const t0 = nowNs(); try scr.onFrame(&sw, warmup + 1 + @as(i32, @intCast(i)));
            const t1 = nowNs(); rendered_after = try hl.headless_render(window);
            const t2 = nowNs();
            mut_s[i] = @as(f64, @floatFromInt(t1 - t0)) / 1e6;
            eng_s[i] = @as(f64, @floatFromInt(t2 - t1)) / 1e6;
            wall_s[i] = @as(f64, @floatFromInt(t2 - t0)) / 1e6;
        }
    } else {
        var scr = try GauntletScreen.build(&sw, cls, tier, use_signals);
        setH(window, props.content.property_id, scr.root); chk(c.ferro_show(window));
        chk(try hl.headless_resize(window, cp.WIN_WIDTH, cp.WIN_HEIGHT, scale));
        _ = try hl.headless_render(window);
        setup_ms = @as(f64, @floatFromInt(nowNs() - t_setup0)) / 1e6;
        var k: i32 = 1; while (k <= warmup) : (k += 1) { scr.onFrame(&sw, k); _ = try hl.headless_render(window); }
        rendered_before = try hl.headless_render(window);
        for (0..@intCast(frames)) |i| {
            const t0 = nowNs(); scr.onFrame(&sw, warmup + 1 + @as(i32, @intCast(i)));
            const t1 = nowNs(); rendered_after = try hl.headless_render(window);
            const t2 = nowNs();
            mut_s[i] = @as(f64, @floatFromInt(t1 - t0)) / 1e6;
            eng_s[i] = @as(f64, @floatFromInt(t2 - t1)) / 1e6;
            wall_s[i] = @as(f64, @floatFromInt(t2 - t0)) / 1e6;
        }
    }

    if (capture_path) |p| if (p[0] != 0) chk(try hl.headless_png_write(window, p, @intCast(std.mem.len(p))));

    var bname: [64]u8 = undefined;
    _ = cp.snprintf(&bname, bname.len, "%.*s/%d", @as(c_int, @intCast(scenario.len)), scenario.ptr, tier);
    var mstr: [32]u8 = undefined;
    _ = cp.snprintf(&mstr, mstr.len, "%.*s", @as(c_int, @intCast(mode.len)), mode.ptr);
    try printGate(@ptrCast(&bname), @ptrCast(&mstr), scale, warmup, frames, setup_ms,
                  mut_s, eng_s, wall_s, rendered_after - rendered_before, try ui.abi.lifetimes.handle_count());
    rel(window);
}
