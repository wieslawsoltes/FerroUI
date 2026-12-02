//! zig build run -Dlib=<the folder of libferroui_capi>
const std = @import("std");

pub fn build(b: *std.Build) void {
    const target = b.standardTargetOptions(.{});
    const optimize = b.standardOptimizeOption(.{});
    const exe = b.addExecutable(.{
        .name = "hello_world",
        // The library is a C library: the program links the C library of the system with it.
        .root_module = b.createModule(.{ .root_source_file = b.path("main.zig"), .target = target, .optimize = optimize, .link_libc = true }),
    });
    if (b.option([]const u8, "lib", "the folder of the FerroUI library")) |folder| {
        exe.root_module.addLibraryPath(.{ .cwd_relative = folder });
        exe.root_module.addRPath(.{ .cwd_relative = folder });
    }
    exe.root_module.linkSystemLibrary("ferroui_capi", .{});
    b.installArtifact(exe);
    const run = b.addRunArtifact(exe);
    b.step("run", "Run the hello world").dependOn(&run.step);
}
