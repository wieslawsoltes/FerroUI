using System;
using System.Reflection;
using Avalonia;
using Avalonia.Headless;
using Avalonia.Interactivity;
using FerroUI.Avalonia.Backends;
using FerroUI.Avalonia.Interop;
using UpstreamPlugin;

namespace DropInHost;

internal sealed class HostApp : Application { }

internal static class Program
{
    private static unsafe int Main()
    {
        Console.WriteLine("FerroUI.Avalonia True Binary Drop-In Compatibility Proof");
        Console.WriteLine("========================================================");

        // Verify UpstreamPlugin.dll was compiled against Avalonia 12.2.1 with PublicKeyToken=c8d484a7012f9a8b
        var pluginAsm = typeof(PluginDashboard).Assembly;
        var avaloniaRef = Array.Find(pluginAsm.GetReferencedAssemblies(), a => a.Name == "Avalonia.Controls");
        if (avaloniaRef == null) throw new Exception("UpstreamPlugin does not reference Avalonia.Controls!");
        var pkt = Convert.ToHexString(avaloniaRef.GetPublicKeyToken() ?? Array.Empty<byte>()).ToLowerInvariant();
        Console.WriteLine($"  UpstreamPlugin compiled ref: {avaloniaRef.Name} v{avaloniaRef.Version} PublicKeyToken={pkt}");

        // Verify loaded runtime assembly is OUR FerroUI.Avalonia shim with identical strong-name identity!
        var loadedControls = typeof(Avalonia.Controls.Window).Assembly;
        var loadedPkt = Convert.ToHexString(loadedControls.GetName().GetPublicKeyToken() ?? Array.Empty<byte>()).ToLowerInvariant();
        Console.WriteLine($"  Loaded runtime assembly:     {loadedControls.GetName().Name} v{loadedControls.GetName().Version} PublicKeyToken={loadedPkt}");
        if (avaloniaRef.Version != loadedControls.GetName().Version || pkt != loadedPkt)
            throw new Exception("Strong-name identity mismatch between upstream plugin and loaded FerroUI shim!");

        // Boot FerroUI Headless + VelloCpu
        AppBuilder.Configure<HostApp>()
            .UseFerroUI(o =>
            {
                o.Windowing = FerroWindowingBackend.Headless;
                o.Renderer = FerroRenderingBackend.VelloCpu;
                o.Theme = FerroThemeKind.Fluent;
            })
            .SetupWithoutStarting();

        // Execute the UNMODIFIED pre-compiled UpstreamPlugin.dll!
        var (win, vm, btn, statusText, badge) = PluginDashboard.Build();
        if (win.FerroHandle == 0 || btn.FerroHandle == 0 || badge.FerroHandle == 0)
            throw new Exception("Pre-compiled upstream Avalonia controls did not materialize native FerroUI handles!");

        // Verify live binding + native C ABI event dispatch through the unmodified plugin!
        if (statusText.Text != "Compiled strictly against official Avalonia 12.2.1")
            throw new Exception($"Initial binding text mismatch: '{statusText.Text}'");

        FerroNative.Check(FerroNative.Api->Raise(btn.FerroHandle, FerroIds.Events.Click));
        if (statusText.Text != "Clicked inside FerroUI Runtime!" || vm.Progress != 100.0)
            throw new Exception($"Upstream plugin Click handler did not update binding: status='{statusText.Text}', progress={vm.Progress}");

        // Render headlessly via FerroUI Vello & capture zero-copy shared-memory pixels
        win.Show();
        using var bmp = win.CaptureRenderedFrame() ?? throw new Exception("CaptureRenderedFrame returned null!");
        using var fb = bmp.Lock();
        var bytes = new ReadOnlySpan<byte>((void*)fb.Address, fb.RowBytes * fb.Size.Height);
        int lit = 0;
        for (int i = 0; i < bytes.Length; i += 4)
            if (bytes[i] != 0 || bytes[i + 1] != 0 || bytes[i + 2] != 0) lit++;

        Console.WriteLine($"  Native Handles:   Window=0x{win.FerroHandle:X}, Button=0x{btn.FerroHandle:X}, CustomBadge=0x{badge.FerroHandle:X}");
        Console.WriteLine($"  Binding & Click:  '{statusText.Text}' (Progress={vm.Progress}%)");
        Console.WriteLine($"  Vello Render:     {bmp.PixelSize.Width}x{bmp.PixelSize.Height}, litPixels={lit:N0}, CustomBadge.Rendered={badge.Rendered}");
        if (lit < 1000) throw new Exception($"Expected non-blank render, got {lit} lit pixels");

        Console.WriteLine("  [PASS] TRUE BINARY DROP-IN COMPATIBILITY VERIFIED (0 RECOMPILATION OF UPSTREAM PLUGIN)!");
        return 0;
    }
}
