//! The tests of the Zig bindings over the library (no window, no display):
//!
//!   make -C samples/CApi test-zig CARGO_FLAGS="--no-default-features --features type-tables"
//!
//! With a library built with the feature `markup` the markup test runs as well (FERROUI_MARKUP=1).

const std = @import("std");
const ui = @import("ferroui");
const build_options = @import("build_options");
const props = ui.props;

comptime {
    // Every declaration of the full bindings is analysed, not only what the tests call.
    std.testing.refAllDecls(ui);
    std.testing.refAllDecls(ui.props);
    std.testing.refAllDecls(ui.events);
}

var checks: usize = 0;

fn check(condition: bool, what: []const u8) void {
    checks += 1;
    if (!condition) {
        std.debug.print("failed: {s}\n", .{what});
        std.process.exit(1);
    }
}

fn testValues() !void {
    const text = try ui.TextBlock.create();
    try text.set(props.text, "Hello");
    try text.set(props.font_size, 20);
    try text.set(props.opacity, 0.5);
    try text.set(props.is_visible, false);
    var buffer: [1024]u8 = undefined;
    check(std.mem.eql(u8, try text.getText(props.text, &buffer), "Hello"), "text");
    check(text.get(props.font_size) == 20, "font size");
    check(text.get(props.opacity) == 0.5, "a property of a base");
    check(!text.get(props.is_visible), "a boolean");
    // An array of 500 bytes (`@splat`: the operator `**` is gone from Zig 0.17).
    const longer_bytes: [500]u8 = @splat('x');
    const longer: []const u8 = &longer_bytes;
    try text.set(props.text, longer);
    check(std.mem.eql(u8, try text.getText(props.text, &buffer), longer), "a long text");
    try text.set(props.text, "Zażółć");
    check(std.mem.eql(u8, try text.getText(props.text, &buffer), "Zażółć"), "UTF-8");
    var small: [4]u8 = undefined;
    check(if (text.getText(props.text, &small)) |_| false else |_| true, "a buffer too small is an error");
    try text.release();

    const button = try ui.Button.create();
    try button.set(props.horizontal_alignment, .center);
    check(button.get(props.horizontal_alignment) == .center, "an enumeration");
    try button.release();
}

fn testChildrenAndAttached() !void {
    const grid = try ui.Grid.create();
    const child = try ui.Border.create();
    try grid.addChild(child);
    try child.set(props.grid_row, 2);
    try child.set(props.grid_column, 1);
    check(child.get(props.grid_row) == 2, "attached row");
    check(child.get(props.grid_column) == 1, "attached column");
    try grid.removeChild(child);
    try child.release();
    try grid.release();
}

fn testWrappers() !void {
    const border = try ui.Border.create();
    try border.set(props.width, 10);
    const control = ui.Control.of(border);
    check(control.handle == border.handle, "the same handle");
    check(control.get(props.width) == 10, "through another wrapper");
    try border.release();
}

var clicks: i64 = 0;

fn clicked(_: ?*anyopaque, _: ui.Handle, _: i64) callconv(.c) i64 {
    clicks += 1;
    return 0;
}

fn testEvents() !void {
    const button = try ui.Button.create();
    const subscription = try button.on(ui.events.click, clicked, null);
    try ui.raiseEvent(button, ui.events.click);
    check(clicks == 1, "the handler ran");
    try subscription.cancel();
    try ui.raiseEvent(button, ui.events.click);
    check(clicks == 1, "cancelled");
    try button.release();
}

fn testErrors() !void {
    const border = try ui.Border.create();
    // `Text` is not a property of a border: a struct of another class is the way to try it.
    check(if (ui.TextBlock.of(border).set(props.text, "no")) |_| false else |_| true, "a failed call");
    check(std.mem.indexOf(u8, ui.lastError(), "Text") != null, "with the message of the library");
    try border.release();
}

// Bitmaps belong to the renderer of an application: without one (these tests) they fail with their
// status, never crash; with one, the whole shared-buffer pattern (docs/c-abi.md, section 32).
fn testImages() !void {
    const not_supported: i32 = -12;
    if (ui.Bitmap.create(8, 8, ui.pixel_bgra8888, ui.alpha_premul)) |bitmap| {
        var lock = try bitmap.lock(ui.buffer_write);
        check(lock.buffer.width == 8 and lock.buffer.stride >= 32, "the memory of a lock");
        lock.memory()[0] = 7;
        try lock.release();
        check(try bitmap.generation() == 2, "a release after a write raises the generation");
        var pixel: [4]u8 = undefined;
        try bitmap.readPixels(0, 0, 1, 1, &pixel, 4);
        check(pixel[0] == 7, "read back");
        try bitmap.release();
    } else |_| {
        check(ui.lastErrorCode() == not_supported, "a bitmap needs a renderer");
    }
    const button = try ui.Button.create();
    check(if (ui.BufferLock.init(button, ui.buffer_read)) |_| false else |_| true, "a button has no memory to lock");
    check(ui.lastErrorCode() == not_supported, "with its status");
    try button.release();
}

var event_handled: f64 = -1;

fn readsTheEvent(_: ?*anyopaque, sender: ui.Handle, _: i64) callconv(.c) i64 {
    event_handled = ui.eventValue(ui.event_handled);
    const source = ui.eventSource();
    if (source.handle != sender) event_handled = -2;
    source.release() catch {};
    ui.eventSetHandled(true) catch {};
    return 0;
}

// The data of the event being handled, from a handler (docs/c-abi.md, section 34).
fn testEventData() !void {
    const button = try ui.Button.create();
    _ = try button.on(ui.events.click, readsTheEvent, null);
    try ui.raiseEvent(button, ui.events.click);
    check(event_handled == 0, "the data of the event from a handler");
    check(std.math.isNan(ui.eventValue(ui.event_key)), "no event outside a handler");
    try button.release();
}

// An animation on the manual clock (docs/c-abi.md, section 36).
fn testAnimations() !void {
    try ui.animationClockManual(true);
    const text = try ui.TextBlock.create();
    const opacity = ui.propertyId("Opacity");
    const fade = try ui.KeyFrameAnimation.create(1);
    try fade.keyFrame(0, opacity, 0);
    try fade.keyFrame(1, opacity, 1);
    try fade.easing("LinearEasing");
    const run = try fade.start(text);
    try ui.animationClockAdvance(0);
    try ui.animationClockAdvance(0.5);
    const midway = ui.c.ferro_get_f64_or(text.handle, opacity, -1);
    check(@abs(midway - 0.5) < 1e-6, "an animation on the manual clock");
    try run.stop();
    check(ui.c.ferro_get_f64_or(text.handle, opacity, -1) == 1.0, "a stopped run gives the value back");
    try ui.animationClockManual(false);
    try fade.release();
    try text.release();
}

fn testMarkup() !void {
    const root = try ui.loadMarkup(
        "<StackPanel xmlns=\"https://github.com/ferroui\" xmlns:x=\"http://schemas.microsoft.com/winfx/2006/xaml\">" ++
            "<TextBlock x:Name=\"Title\" Text=\"From markup\" /></StackPanel>",
    );
    const title = ui.TextBlock.of(try root.find("Title"));
    var buffer: [64]u8 = undefined;
    check(std.mem.eql(u8, try title.getText(props.text, &buffer), "From markup"), "a named element of markup");
    check(if (root.find("Missing")) |_| false else |_| true, "a missing name is an error");
    try title.release();
    try root.release();
}

fn testModelV2AndTrimmed() !void {
    check(ui.hasSymbol("ferro_init"), "hasSymbol finds core export");
    check(!ui.hasSymbol("ferro_nonexistent_trimmed_symbol"), "hasSymbol rejects absent export");
    check(ui.generated.FERRO_CONTROLS_CLICK_MODE_PRESS == 1, "model v2 enum constant");
    const thickness = ui.generated.FerroBaseThickness{ .left = 1.0, .top = 2.0, .right = 3.0, .bottom = 4.0 };
    check(thickness.left == 1.0 and thickness.bottom == 4.0, "model v2 struct fields");

    if (build_options.trimmed) {
        check(!ui.hasSymbol("ferro_operation_new"), "trimmed library omits operations");
    }

    if (ui.hasSymbol("ferro_operation_new")) {
        var op = try ui.Operation.create();
        check((try op.status()) == ui.ferro_pending, "operation starts pending");
        try op.setProgress(0.5);
        const p = try op.progress();
        check(p > 0.49 and p < 0.51, "operation progress round-trip");
        try op.setValue(42);
        try op.complete(ui.ferro_ok, "");
        check((try op.status()) == ui.ferro_ok, "operation completed");
        check((try op.value()) == 42, "operation value round-trip");
        try op.release();
    } else {
        if (ui.Operation.create()) |_| {
            check(false, "trimmed library must fail missing operation symbol");
        } else |err| {
            check(err == ui.Error.NotSupported and std.mem.indexOf(u8, ui.lastNotSupportedMessage(), "ferroui.json") != null, "trimmed library reports NotSupported naming ferroui.json");
        }
    }

    var empty_slice = ui.SliceView(f32){ .data = null, .count = 0, .item_size = @sizeOf(f32), .token = 0 };
    check(empty_slice.slice().len == 0, "SliceView Zig slice");
    try empty_slice.release();

    if (!ui.hasSymbol("ferro_border_set_border_thickness")) {
        if (ui.generated.ferro_border_set_border_thickness(0, thickness)) |_| {
            check(false, "absent generated symbol must fail NotSupported");
        } else |err| {
            check(err == ui.Error.NotSupported and std.mem.indexOf(u8, ui.lastNotSupportedMessage(), "ferroui.json") != null, "absent generated symbol reports NotSupported naming ferroui.json");
        }
    }
}

fn testSignalsFramesAndFullAbi() !void {
    check((try ui.abi.core.abi_version()) == ui.constants.FERRO_ABI_VERSION, "ui.abi.core.abi_version");

    const signals = try ui.SignalTable.init(128);
    var font_sig = try signals.createF64(14.0);
    defer font_sig.free();
    var count_sig = try signals.createI64(7);
    defer count_sig.free();
    var vis_sig = try signals.createBool(true);
    defer vis_sig.free();
    check(font_sig.getF64() == 14.0 and count_sig.getI64() == 7 and vis_sig.getBool(), "signal initial values");
    check(!font_sig.setF64IfChanged(14.0), "setF64IfChanged short-circuits identical value");
    check(font_sig.setF64IfChanged(18.5) and font_sig.getF64() == 18.5, "setF64IfChanged writes new value");

    const tb = try ui.TextBlock.create();
    defer tb.release() catch {};
    const binding = try font_sig.bind(tb, props.font_size.property_id);
    {
        const batch = ui.BatchScope.begin();
        font_sig.setF64(22.0);
        check((try signals.apply()) == 0, "apply deferred inside BatchScope");
        try batch.end();
    }
    check(tb.get(props.font_size) == 22.0, "BatchScope flushes on outermost exit");
    try ui.Signal.unbind(binding);

    const root = try ui.Border.create();
    defer root.release() catch {};
    var frame = ui.FrameEncoder.init(std.heap.page_allocator);
    defer frame.deinit();
    try frame.open(ui.StackPanel.type_id, 10);
    try frame.f64Val(props.spacing.property_id, 6.0);
    try frame.open(ui.TextBlock.type_id, 1);
    try frame.str(props.text.property_id, "FrameText");
    try frame.bind(props.font_size.property_id, font_sig.slot);
    try frame.close();
    try frame.close();
    check(frame.len() > 0 and (frame.len() % 8) == 0, "FrameEncoder 8-byte alignment");
    try frame.commit(root);
    const found = ui.FrameEncoder.find(root, 1);
    check(found != null, "FrameEncoder.find locates child");
    if (found) |child_obj| {
        defer child_obj.release() catch {};
        const child_tb = ui.TextBlock.of(child_obj);
        var buf: [64]u8 = undefined;
        check(std.mem.eql(u8, try child_tb.getText(props.text, &buf), "FrameText"), "FrameEncoder text committed");
        font_sig.setF64(30.0);
        check((try signals.apply()) >= 1 and child_tb.get(props.font_size) == 30.0, "bound frame signal applied");
    }
    try ui.FrameEncoder.clear(root);

    if (ui.hasSymbol("ferro_operation_new")) {
        const op_id = try ui.abi.operations.operation_new();
        check(op_id > 0 and (try ui.abi.operations.operation_status(op_id)) == ui.ferro_pending, "ui.abi.operations works");
        check((try ui.abi.operations.operation_release(op_id)) == ui.ferro_ok, "ui.abi.operations release");
    } else {
        if (ui.abi.operations.operation_new()) |_| {
            check(false, "trimmed ui.abi.operations must fail NotSupported");
        } else |err| {
            check(err == ui.Error.NotSupported and std.mem.indexOf(u8, ui.lastNotSupportedMessage(), "ferroui.json") != null, "trimmed ui.abi.operations reports NotSupported naming ferroui.json");
        }
    }
}

pub fn main() !void {
    try ui.init();
    try ui.checkLibrary();
    try testValues();
    try testChildrenAndAttached();
    try testWrappers();
    try testEvents();
    try testErrors();
    try testSignalsFramesAndFullAbi();
    if (!build_options.trimmed) {
        try testImages();
        try testEventData();
        try testAnimations();
    }
    try testModelV2AndTrimmed();
    if (!build_options.trimmed) {
        if (std.c.getenv("FERROUI_MARKUP")) |markup| {
            if (std.mem.eql(u8, std.mem.span(markup), "1")) try testMarkup();
        }
    }
    std.debug.print("ok: {d} checks\n", .{checks});
}
