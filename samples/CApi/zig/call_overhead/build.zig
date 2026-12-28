//! zig build -Doptimize=ReleaseFast -Dlib=<dir>
const std = @import("std");

pub fn build(b: *std.Build) void {
    const target = b.standardTargetOptions(.{});
    const optimize = b.standardOptimizeOption(.{});
    const ferroui = b.createModule(.{ .root_source_file = b.path("../../../../bindings/zig/full/ferroui.zig"), .target = target, .optimize = optimize });
    const exe = b.addExecutable(.{
        .name = "call_overhead_zig",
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
    }
    if (b.option([]const u8, "rpath", "runtime rpath for libferroui_capi")) |rp| {
        exe.root_module.addRPath(.{ .cwd_relative = rp });
    } else if (b.option([]const u8, "lib", "the folder of the FerroUI library")) |folder| {
        exe.root_module.addRPath(.{ .cwd_relative = folder });
    }
    exe.root_module.linkSystemLibrary("ferroui_capi", .{});
    b.installArtifact(exe);
    const run = b.addRunArtifact(exe);
    b.step("run", "Run Zig C ABI call_overhead microbenchmarks").dependOn(&run.step);
}
