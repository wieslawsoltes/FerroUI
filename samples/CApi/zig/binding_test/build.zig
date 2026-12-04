//! zig build run -Dlib=<the folder of libferroui_capi>: the tests over the full bindings.
const std = @import("std");

pub fn build(b: *std.Build) void {
    const target = b.standardTargetOptions(.{});
    const optimize = b.standardOptimizeOption(.{});
    const ferroui = b.createModule(.{ .root_source_file = b.path("../../../../bindings/zig/full/ferroui.zig"), .target = target });
    const exe = b.addExecutable(.{
        .name = "binding_test",
        .root_module = b.createModule(.{
            .root_source_file = b.path("main.zig"),
            .target = target,
            .optimize = optimize,
            .imports = &.{.{ .name = "ferroui", .module = ferroui }},
            .link_libc = true,
        }),
    });
    if (b.option([]const u8, "lib", "the folder of the FerroUI library")) |folder| {
        exe.root_module.addLibraryPath(.{ .cwd_relative = folder });
        exe.root_module.addRPath(.{ .cwd_relative = folder });
    }
    exe.root_module.linkSystemLibrary("ferroui_capi", .{});
    b.installArtifact(exe);
    const run = b.addRunArtifact(exe);
    b.step("run", "Run the tests of the bindings").dependOn(&run.step);
}
