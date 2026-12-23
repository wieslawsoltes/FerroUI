using System;
using System.IO;
using SkiaSharp;

namespace UpstreamSkiaV4Plugin;

/// <summary>
/// Precompiled STRICTLY against official NuGet SkiaSharp 4.159.0 (v4.159.0.0, PKT=0738eb9f132ed756).
/// Loaded and executed unmodified on FerroUI.SkiaSharp 4.159.0-ferroui.1 without recompilation,
/// exercising SkiaSharp v4 and Skia Graphite APIs.
/// </summary>
public static class OfficialSkiaV4Renderer
{
    public static (
        byte[] WebpBytes,
        uint PathBuilderPixel,
        uint MeshPixel,
        uint AsyncReadPixel,
        bool GraphiteProbed,
        string FourByteTagText) RenderV4Suite()
    {
        using var surface = SKSurface.Create(new SKImageInfo(200, 120, SKColorType.Rgba8888, SKAlphaType.Premul))
            ?? throw new InvalidOperationException("SKSurface.Create returned null");
        var canvas = surface.Canvas;
        canvas.Clear(SKColor.Parse("#FF101824".AsSpan()));

        // 1. SkiaSharp v4 SKPathBuilder + Detach + SKPaint.GetFillPath(SKPathBuilder) + GetFastBounds
        using var pb = new SKPathBuilder();
        pb.MoveTo(10, 10);
        pb.LineTo(90, 10);
        pb.LineTo(90, 60);
        pb.LineTo(10, 60);
        pb.Close();
        using var detached = pb.Detach();
        using (var fillPaint = new SKPaint { Style = SKPaintStyle.Fill, Color = new SKColor(230, 80, 40, 255), IsAntialias = true })
        {
            canvas.DrawPath(detached, fillPaint);
        }

        using (var strokePaint = new SKPaint { Style = SKPaintStyle.Stroke, StrokeWidth = 4f })
        using (var fillOut = new SKPathBuilder())
        {
            if (!strokePaint.GetFillPath(detached, fillOut))
                throw new InvalidOperationException("SKPaint.GetFillPath(SKPathBuilder) failed");
            using var fillPath = fillOut.Detach();
            if (fillPath.IsEmpty)
                throw new InvalidOperationException("SKPaint.GetFillPath produced empty path");
            if (!strokePaint.GetFastBounds(new SKRect(0, 0, 10, 10), out var fb) || fb.Width <= 10f)
                throw new InvalidOperationException("SKPaint.GetFastBounds failed");
        }

        // 2. SkiaSharp v4 SKMesh* pipeline + SKCanvas.DrawMesh
        var specBuilder = SKMeshSpecification.CreateBuilder(
            "Varyings main(const Attributes a) { Varyings v; v.position = a.pos; return v; }",
            "float2 main(const Varyings v) { return v.position; }");
        specBuilder.AddAttribute("pos", SKMeshSpecificationAttributeType.Float2);
        specBuilder.AddAttribute("color", SKMeshSpecificationAttributeType.Ubyte4Unorm);
        using var spec = specBuilder.Build(out _) ?? throw new InvalidOperationException("SKMeshSpecification failed");
        byte[] vbuf = new byte[3 * 12];
        static void PutV(byte[] d, int i, float x, float y, byte r, byte g, byte b, byte a)
        {
            int o = i * 12;
            BitConverter.TryWriteBytes(d.AsSpan(o, 4), x);
            BitConverter.TryWriteBytes(d.AsSpan(o + 4, 4), y);
            d[o + 8] = r; d[o + 9] = g; d[o + 10] = b; d[o + 11] = a;
        }
        PutV(vbuf, 0, 110, 10, 30, 210, 160, 255);
        PutV(vbuf, 1, 190, 10, 30, 210, 160, 255);
        PutV(vbuf, 2, 150, 90, 30, 210, 160, 255);
        using var vb = SKMeshVertexBuffer.Create(vbuf) ?? throw new InvalidOperationException("SKMeshVertexBuffer failed");
        using var mb = spec.CreateMeshBuilder();
        mb.Mode = SKMeshMode.Triangles;
        mb.Bounds = new SKRect(110, 10, 190, 90);
        mb.SetVertexBuffer(vb);
        using var mesh = mb.Build(out _) ?? throw new InvalidOperationException("SKMesh build failed");
        using (var mp = new SKPaint())
        using (var dstBlender = SKBlender.CreateBlendMode(SKBlendMode.Dst))
        {
            canvas.DrawMesh(mesh, dstBlender, mp);
        }

        // 3. v4 filters, CICP ColorSpace, SKTypeface.Empty, SKFourByteTag
        using var overdraw = SKColorFilter.CreateOverdraw(new[] { SKColors.Black, SKColors.Blue, SKColors.Green, SKColors.Yellow, SKColors.Orange, SKColors.Red });
        using var crop = SKImageFilter.CreateCrop(new SKRect(0, 0, 100, 100));
        using var emptyIf = SKImageFilter.CreateEmpty();
        using var shMask = SKMaskFilter.CreateShader(SKShader.CreateEmpty()!);
        using var cicp = SKColorSpace.CreateCicp(SKColorspacePrimariesCicp.Rec709, SKColorspaceTransferFnCicp.Iec6196621);
        if (overdraw is null || crop is null || emptyIf is null || shMask is null || cicp is null || !SKTypeface.Empty.IsEmpty)
            throw new InvalidOperationException("v4 effect/colorspace/typeface factory failed");

        var tag = SKFourByteTag.Parse("wght");

        // 4. Skia Graphite API types & backend probing
        _ = SKGraphiteContext.IsBackendAvailable(SKGraphiteBackend.Vulkan);
        _ = SKGraphiteContext.IsBackendAvailable(SKGraphiteBackend.Metal);
        _ = SKGraphiteContext.IsBackendAvailable(SKGraphiteBackend.Dawn);
        var opts = new SKGraphiteContextOptions { InternalMultisampleCount = 4, GpuBudgetInBytes = 64L * 1024 * 1024 };
        using var vkCfg = new SKGraphiteVkBackendContext { MaxApiVersion = 0x00403000 };
        _ = SKGraphiteContext.CreateVulkan(vkCfg, opts);

        // 5. v4 SKSurface.RequestReadPixels + SKWebpEncoder
        uint asyncPx = 0;
        surface.RequestReadPixels(new SKImageInfo(200, 120, SKColorType.Rgba8888, SKAlphaType.Premul), new SKRectI(0, 0, 200, 120), res =>
        {
            if (res != null)
            {
                var span = res.GetPlaneData(0);
                int idx = (35 * 200 + 50) * 4;
                asyncPx = (uint)new SKColor(span[idx], span[idx + 1], span[idx + 2], span[idx + 3]);
            }
        });

        using var pm = surface.PeekPixels() ?? throw new InvalidOperationException("PeekPixels failed");
        var pbPx = pm.GetPixelColor(50, 35);
        var meshPx = pm.GetPixelColor(150, 35);

        using var webp = SKWebpEncoder.Encode(pm, new SKWebpEncoderOptions(SKWebpEncoderCompression.Lossless, 100f))
            ?? throw new InvalidOperationException("SKWebpEncoder.Encode failed");

        return (webp.ToArray(), (uint)pbPx, (uint)meshPx, asyncPx, true, tag.ToString());
    }
}
