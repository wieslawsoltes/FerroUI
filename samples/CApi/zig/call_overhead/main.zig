//! Low-level C ABI call overhead microbenchmarks for Zig bindings (Issue #2552, Epic #2549).
const std = @import("std");
const ui = @import("ferroui");
const props = ui.props;

const ctime = @cImport({
    @cInclude("time.h");
    @cInclude("stdio.h");
});

fn nowNs() i64 {
    var ts: ctime.struct_timespec = undefined;
    _ = ctime.clock_gettime(ctime.CLOCK_MONOTONIC, &ts);
    return @as(i64, @intCast(ts.tv_sec)) * 1_000_000_000 + @as(i64, @intCast(ts.tv_nsec));
}

var sink: f64 = 0.0;
var clicks: i64 = 0;

fn onClick(_: ?*anyopaque, _: ui.Handle, _: i64) callconv(.c) i64 {
    clicks += 1;
    return 0;
}

fn measure(comptime name: [*:0]const u8, iterations: usize, ctx: anytype, comptime body: fn (@TypeOf(ctx), usize) void) void {
    var samples: [9]f64 = undefined;
    for (0..iterations) |i| body(ctx, i);
    for (0..9) |s| {
        const t0 = nowNs();
        for (0..iterations) |i| body(ctx, i);
        const elapsed = nowNs() - t0;
        samples[s] = @as(f64, @floatFromInt(elapsed)) / @as(f64, @floatFromInt(iterations));
    }
    std.mem.sort(f64, &samples, {}, std.sort.asc(f64));
    _ = ctime.printf("%-44s %9.1f ns/op\n", name, samples[4]);
}

pub fn main() !void {
    if (ui.c.ferro_init() != 0) return error.InitFailed;
    const tb = try ui.TextBlock.create();
    defer tb.release() catch {};
    const btn = try ui.Button.create();
    defer btn.release() catch {};
    const root = try ui.Border.create();
    defer root.release() catch {};

    _ = ctime.printf("call_overhead (Zig): the median of 9 samples\n");

    measure("write FontSize (f64)", 200_000, tb, struct {
        fn run(t: ui.TextBlock, i: usize) void {
            t.set(props.font_size, if ((i & 1) != 0) 13.0 else 12.0) catch unreachable;
        }
    }.run);

    measure("read FontSize (get_f64_or)", 200_000, tb, struct {
        fn run(t: ui.TextBlock, _: usize) void {
            const v = t.get(props.font_size);
            @as(*volatile f64, @ptrCast(&sink)).* = v;
        }
    }.run);

    measure("write Text (UTF-8 + length)", 200_000, tb, struct {
        fn run(t: ui.TextBlock, i: usize) void {
            t.set(props.text, if ((i & 1) != 0) "Hello, World!" else "Clicked 1 time") catch unreachable;
        }
    }.run);

    measure("raise Click (no handler)", 50_000, btn, struct {
        fn run(b: ui.Button, _: usize) void {
            ui.raiseEvent(b, ui.events.click) catch unreachable;
        }
    }.run);

    const sub = try btn.on(ui.events.click, onClick, null);
    defer sub.cancel() catch {};
    measure("raise Click (1 Zig callback)", 50_000, btn, struct {
        fn run(b: ui.Button, _: usize) void {
            ui.raiseEvent(b, ui.events.click) catch unreachable;
        }
    }.run);

    // Cached lazy ABI call (`abi.lifetimes.handleCount`)
    measure("lazy abi.lifetimes.handleCount", 200_000, {}, struct {
        fn run(_: void, _: usize) void {
            const n = ui.abi.lifetimes.handle_count() catch 0;
            @as(*volatile f64, @ptrCast(&sink)).* = @floatFromInt(n);
        }
    }.run);

    // Signals (1024 slots)
    const table = try ui.SignalTable.init(1024);
    var sig = try table.createF64(12.0);
    defer sig.free();
    _ = try sig.bind(tb, props.font_size.property_id);
    _ = try table.apply();

    measure("signal load (atomic)", 1_000_000, sig, struct {
        fn run(s: ui.Signal, _: usize) void {
            @as(*volatile f64, @ptrCast(&sink)).* = s.getF64();
        }
    }.run);

    measure("signal store (atomic)", 1_000_000, sig, struct {
        fn run(s: ui.Signal, i: usize) void {
            s.setF64(if ((i & 1) != 0) 13.0 else 12.0);
        }
    }.run);

    const SigCtx = struct { s: ui.Signal, t: ui.SignalTable };
    measure("signal store + apply (1024 slots)", 200_000, SigCtx{ .s = sig, .t = table }, struct {
        fn run(c: SigCtx, i: usize) void {
            c.s.setF64(if ((i & 1) != 0) 13.0 else 12.0);
            _ = c.t.apply() catch unreachable;
        }
    }.run);

    // FrameEncoder: 100 text blocks (encode-only and encode+commit)
    var enc = ui.FrameEncoder.init(std.heap.c_allocator);
    defer enc.deinit();
    var labels: [100][16]u8 = undefined;
    var label_slices: [100][]const u8 = undefined;
    for (0..100) |n| {
        const len = ctime.snprintf(&labels[n], 16, "Item %d", @as(c_int, @intCast(n)));
        label_slices[n] = labels[n][0..@intCast(len)];
    }

    const EncCtx = struct { e: *ui.FrameEncoder, r: ui.Border, ls: *const [100][]const u8 };
    const ectx = EncCtx{ .e = &enc, .r = root, .ls = &label_slices };

    measure("FrameEncoder 100-tb encode only", 50_000, ectx, struct {
        fn run(c: EncCtx, i: usize) void {
            c.e.reset();
            c.e.open(ui.StackPanel.type_id, 0) catch unreachable;
            for (0..100) |n| {
                c.e.open(ui.TextBlock.type_id, @intCast(n + 1)) catch unreachable;
                c.e.str(props.text.property_id, if (n == 0) (if ((i & 1) != 0) "Hello, World!" else "Clicked 1 time") else c.ls[n]) catch unreachable;
                c.e.close() catch unreachable;
            }
            c.e.close() catch unreachable;
            @as(*volatile f64, @ptrCast(&sink)).* = @floatFromInt(c.e.len());
        }
    }.run);

    measure("FrameEncoder 100-tb encode + commit", 10_000, ectx, struct {
        fn run(c: EncCtx, i: usize) void {
            c.e.reset();
            c.e.open(ui.StackPanel.type_id, 0) catch unreachable;
            for (0..100) |n| {
                c.e.open(ui.TextBlock.type_id, @intCast(n + 1)) catch unreachable;
                c.e.str(props.text.property_id, if (n == 0) (if ((i & 1) != 0) "Hello, World!" else "Clicked 1 time") else c.ls[n]) catch unreachable;
                c.e.close() catch unreachable;
            }
            c.e.close() catch unreachable;
            c.e.commit(c.r) catch unreachable;
        }
    }.run);
    ui.FrameEncoder.clear(root) catch {};
}
