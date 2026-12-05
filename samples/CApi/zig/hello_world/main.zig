//! Hello, World! in Zig through the generated bindings of FerroUI (bindings/README.md): a window
//! with a text and a button whose clicks change its text, the Zig version of hello_world.c.
//!
//!   make -C samples/CApi run-zig
//!
//! FERROUI_SMOKE_EXIT_MS=<n> closes the window after n milliseconds.

const ui = @import("ferroui/ferroui.zig");
const props = ui.props;

var clicks: i64 = 0;

fn clicked(_: ?*anyopaque, sender: ui.Handle, _: i64) callconv(.c) i64 {
    clicks += 1;
    const button = ui.Button{ .handle = sender };
    var text: [32]u8 = undefined;
    const label = if (clicks == 1) "Clicked 1 time" else formatClicks(&text);
    button.set(props.content, label) catch {};
    return 0;
}

fn formatClicks(buffer: *[32]u8) []const u8 {
    const prefix = "Clicked ";
    const suffix = " times";
    @memcpy(buffer[0..prefix.len], prefix);
    var digits: [20]u8 = undefined;
    var count: usize = 0;
    var value: u64 = @intCast(clicks);
    while (true) {
        digits[count] = @intCast('0' + value % 10);
        count += 1;
        value /= 10;
        if (value == 0) break;
    }
    var at: usize = prefix.len;
    while (count > 0) {
        count -= 1;
        buffer[at] = digits[count];
        at += 1;
    }
    @memcpy(buffer[at .. at + suffix.len], suffix);
    return buffer[0 .. at + suffix.len];
}

fn start(_: i64) callconv(.c) i64 {
    build() catch return 1;
    return 0;
}

fn build() ui.Error!void {
    const text = try ui.TextBlock.create();
    try text.set(props.text, "Hello, World!");
    try text.set(props.font_size, 28);

    const button = try ui.Button.create();
    try button.set(props.horizontal_alignment, .center);
    try button.set(props.content, "Click me");
    _ = try button.on(ui.events.click, clicked, null);

    const panel = try ui.StackPanel.create();
    try panel.set(props.horizontal_alignment, .center);
    try panel.set(props.vertical_alignment, .center);
    try panel.set(props.spacing, 12);
    try panel.addChild(text);
    try panel.addChild(button);

    const window = try ui.Window.create();
    try window.set(props.title, "Hello, World!");
    try window.set(props.width, 400);
    try window.set(props.height, 240);
    try window.addChild(panel);
    try window.show();

    // The window holds its tree and the platform holds the open window.
    try text.release();
    try button.release();
    try panel.release();
    try window.release();
}

pub fn main() !void {
    try ui.runApp(start, 0);
}
