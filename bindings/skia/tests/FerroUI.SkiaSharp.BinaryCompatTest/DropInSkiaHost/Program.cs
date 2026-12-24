using System;
using System.IO;
using FerroUI.SkiaSharp.Interop;
using SkiaSharp;
using UpstreamSkiaPlugin;

internal static class Program
{
    private static int Main()
    {
        Console.WriteLine("=== FerroUI.SkiaSharp Binary Drop-In Compatibility Proof ===");
        Console.WriteLine($"Loaded SkiaSharp: {typeof(SKCanvas).Assembly.FullName}");
        Console.WriteLine($"SkiaSharp Location: {typeof(SKCanvas).Assembly.Location}");

        // Verify ZERO upstream libSkiaSharp.so exists in output directory!
        string baseDir = AppContext.BaseDirectory;
        foreach (var f in Directory.EnumerateFiles(baseDir, "*SkiaSharp*.so", SearchOption.AllDirectories))
            throw new Exception($"Upstream native libSkiaSharp leaked into output: {f}");

        var (png, centerArgb, gradRightArgb, textWidth) = OfficialSkiaRenderer.RenderBanner();

        Console.WriteLine($"Native Skia runtime: {FerroSkiaNative.LoadedLibraryPath}");
        Console.WriteLine($"PNG bytes: {png.Length}, Center: 0x{centerArgb:X8}, GradRight: 0x{gradRightArgb:X8}, TextWidth: {textWidth:F1}");

        if (png.Length < 100 || png[0] != 0x89 || png[1] != 0x50 || png[2] != 0x4E || png[3] != 0x47)
            throw new Exception("Output is not a valid PNG");

        var center = new SKColor(centerArgb);
        if (center.Red != 220 || center.Green != 50 || center.Blue != 90 || center.Alpha != 255)
            throw new Exception($"Unexpected center pixel: {center}");

        var gr = new SKColor(gradRightArgb);
        if (gr.Red < 200 || gr.Green < 150 || gr.Blue > 60)
            throw new Exception($"Unexpected gradient right pixel: {gr}");

        if (textWidth <= 20f)
            throw new Exception($"Unexpected text width: {textWidth}");

        if (FerroSkiaNative.LoadedLibraryPath == null || !FerroSkiaNative.LoadedLibraryPath.Contains("ferroui_skia_capi"))
            throw new Exception($"Expected libferroui_skia_capi, got {FerroSkiaNative.LoadedLibraryPath}");

        Console.WriteLine("[PASS] Official SkiaSharp 3.119.4 precompiled binary executed unmodified on packed FerroUI.SkiaSharp (zero libSkiaSharp.so)!");
        return 0;
    }
}
