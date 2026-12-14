using System;
using System.IO;
using FerroUI.SkiaSharp.Interop;
using SkiaSharp;
using UpstreamSkiaV4Plugin;

internal static class Program
{
    private static int Main()
    {
        Console.WriteLine("=== FerroUI.SkiaSharp v4 (4.159.0 + Graphite) Binary Drop-In Proof ===");
        var asm = typeof(SKCanvas).Assembly;
        Console.WriteLine($"Loaded SkiaSharp: {asm.FullName}");
        Console.WriteLine($"SkiaSharp Location: {asm.Location}");

        if (asm.GetName().Version != new Version(4, 159, 0, 0))
            throw new Exception($"Expected SkiaSharp v4.159.0.0, got {asm.GetName().Version}");

        string baseDir = AppContext.BaseDirectory;
        foreach (var f in Directory.EnumerateFiles(baseDir, "*SkiaSharp*.so", SearchOption.AllDirectories))
            throw new Exception($"Upstream native libSkiaSharp leaked into output: {f}");

        var (webp, pbArgb, meshArgb, asyncArgb, graphiteProbed, tagText) = OfficialSkiaV4Renderer.RenderV4Suite();

        Console.WriteLine($"Native Skia runtime: {FerroSkiaNative.LoadedLibraryPath} (C ABI v3={FerroSkiaNative.HasV3})");
        Console.WriteLine($"WebP bytes: {webp.Length}, PathBuilderPx: 0x{pbArgb:X8}, MeshPx: 0x{meshArgb:X8}, AsyncPx: 0x{asyncArgb:X8}, Tag: {tagText}");

        if (webp.Length < 20 || webp[0] != (byte)'R' || webp[1] != (byte)'I' || webp[2] != (byte)'F' || webp[3] != (byte)'F'
            || webp[8] != (byte)'W' || webp[9] != (byte)'E' || webp[10] != (byte)'B' || webp[11] != (byte)'P')
            throw new Exception("Output is not a valid WebP");

        var pbColor = new SKColor(pbArgb);
        if (pbColor.Red != 230 || pbColor.Green != 80 || pbColor.Blue != 40 || pbColor.Alpha != 255)
            throw new Exception($"Unexpected PathBuilder pixel: {pbColor}");

        var meshColor = new SKColor(meshArgb);
        if (Math.Abs(meshColor.Red - 30) > 4 || Math.Abs(meshColor.Green - 210) > 4 || Math.Abs(meshColor.Blue - 160) > 4)
            throw new Exception($"Unexpected SKMesh pixel: {meshColor}");

        if (asyncArgb != pbArgb)
            throw new Exception($"RequestReadPixels mismatch: 0x{asyncArgb:X8} vs 0x{pbArgb:X8}");

        if (!graphiteProbed || tagText != "wght")
            throw new Exception($"Graphite/FourByteTag verification failed: probed={graphiteProbed}, tag={tagText}");

        if (!FerroSkiaNative.HasV3 || FerroSkiaNative.LoadedLibraryPath == null || !FerroSkiaNative.LoadedLibraryPath.Contains("ferroui_skia_capi"))
            throw new Exception($"Expected C ABI v3 libferroui_skia_capi, got {FerroSkiaNative.LoadedLibraryPath}");

        Console.WriteLine("[PASS] Official SkiaSharp 4.159.0 + Graphite precompiled binary executed unmodified on packed FerroUI.SkiaSharp 4.159.0-ferroui.1 (zero libSkiaSharp.so)!");
        return 0;
    }
}
