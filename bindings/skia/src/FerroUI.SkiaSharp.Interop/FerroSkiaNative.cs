using System;
using System.IO;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Threading;

namespace FerroUI.SkiaSharp.Interop;

[StructLayout(LayoutKind.Sequential)]
public struct FerroSkiaInlinePaintNative
{
    public uint Color;
    public uint Flags;
    public float StrokeWidth;
    public float StrokeMiter;

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public readonly bool BitEquals(in FerroSkiaInlinePaintNative other) =>
        Color == other.Color
        && Flags == other.Flags
        && BitConverter.SingleToUInt32Bits(StrokeWidth) == BitConverter.SingleToUInt32Bits(other.StrokeWidth)
        && BitConverter.SingleToUInt32Bits(StrokeMiter) == BitConverter.SingleToUInt32Bits(other.StrokeMiter);
}

[StructLayout(LayoutKind.Sequential)]
public unsafe struct FerroSkiaImageInfoNative
{
    public int Width;
    public int Height;
    public int ColorType;
    public int AlphaType;
    public void* ColorSpace;
}

[StructLayout(LayoutKind.Sequential)]
public struct FerroSkiaRectNative
{
    public float Left;
    public float Top;
    public float Right;
    public float Bottom;
}

[StructLayout(LayoutKind.Sequential)]
public struct FerroSkiaIRectNative
{
    public int Left;
    public int Top;
    public int Right;
    public int Bottom;
}

[StructLayout(LayoutKind.Sequential)]
public struct FerroSkiaFontMetricsNative
{
    public uint Flags;
    public float Top;
    public float Ascent;
    public float Descent;
    public float Bottom;
    public float Leading;
    public float AvgCharWidth;
    public float MaxCharWidth;
    public float XMin;
    public float XMax;
    public float XHeight;
    public float CapHeight;
    public float UnderlineThickness;
    public float UnderlinePosition;
    public float StrikeoutThickness;
    public float StrikeoutPosition;
}

[StructLayout(LayoutKind.Sequential)]
public struct FerroSkiaSamplingNative
{
    public int MaxAniso;
    public int UseCubic;
    public float CubicB;
    public float CubicC;
    public int Filter;
    public int Mipmap;
}

[StructLayout(LayoutKind.Sequential)]
public unsafe struct FerroSkiaRingNative
{
    public uint Layout;
    public uint Capacity;
    public byte* Buffer;
    public uint* WritePos;
    public ulong* FlushCount;
    public ulong* OpCount;
}

/// <summary>
/// Versioned C ABI function-pointer table mirroring `FerroSkiaApiTable` (v2) in
/// `bindings/skia/native/src/api_table.rs`. Only O(1) non-allocating leaf queries
/// and POD setters use `[SuppressGCTransition]`.
/// </summary>
[StructLayout(LayoutKind.Sequential)]
public unsafe struct FerroSkiaApiTableNative
{
    public uint Version;
    public uint StructSize;

    // Shared-memory command ring
    public delegate* unmanaged[Cdecl]<uint, FerroSkiaRingNative*> RingInit;
    public delegate* unmanaged[Cdecl]<void*, long> RingFlush;

    // Surface
    public delegate* unmanaged[Cdecl]<FerroSkiaImageInfoNative*, nuint, void*> SurfaceNewRaster;
    public delegate* unmanaged[Cdecl]<FerroSkiaImageInfoNative*, byte*, nuint, void*> SurfaceNewRasterDirect;
    public delegate* unmanaged[Cdecl]<int, int, void*> SurfaceNewNull;
    public delegate* unmanaged[Cdecl]<void*, void> SurfaceDestroy;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<void*, void*> SurfaceCanvas;
    public delegate* unmanaged[Cdecl]<void*, void*> SurfaceSnapshot;
    public delegate* unmanaged[Cdecl]<void*, FerroSkiaIRectNative*, void*> SurfaceSnapshotBounds;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<void*, byte**, nuint*, FerroSkiaImageInfoNative*, byte> SurfacePeekPixels;
    public delegate* unmanaged[Cdecl]<void*, FerroSkiaImageInfoNative*, byte*, nuint, int, int, byte> SurfaceReadPixels;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<void*, void> SurfaceFlush;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<void*, FerroSkiaImageInfoNative*, byte> SurfaceGetInfo;

    // Canvas queries & direct draws
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<void*, int> CanvasSaveCount;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<void*, float*, byte> CanvasGetTotalMatrix;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<void*, FerroSkiaIRectNative*, byte> CanvasGetDeviceClipBounds;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<void*, FerroSkiaRectNative*, byte> CanvasGetLocalClipBounds;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<void*, FerroSkiaRectNative*, byte> CanvasQuickRejectRect;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<void*, void*, byte> CanvasQuickRejectPath;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<void*, void> CanvasDiscard;
    public delegate* unmanaged[Cdecl]<void*, float, float, float, float, void*, void> CanvasDrawRectDirect;
    public delegate* unmanaged[Cdecl]<void*, float, float, float, void*, void> CanvasDrawCircleDirect;

    // Paint
    public delegate* unmanaged[Cdecl]<void*> PaintNew;
    public delegate* unmanaged[Cdecl]<void*, void*> PaintClone;
    public delegate* unmanaged[Cdecl]<void*, void> PaintDestroy;
    public delegate* unmanaged[Cdecl]<void*, void> PaintReset;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<void*, FerroSkiaInlinePaintNative*, void> PaintSyncPod;
    public delegate* unmanaged[Cdecl]<void*, void*, void> PaintSetShader;
    public delegate* unmanaged[Cdecl]<void*, void*, void> PaintSetColorFilter;
    public delegate* unmanaged[Cdecl]<void*, void*, void> PaintSetImageFilter;
    public delegate* unmanaged[Cdecl]<void*, void*, void> PaintSetMaskFilter;
    public delegate* unmanaged[Cdecl]<void*, void*, void> PaintSetPathEffect;

    // Path
    public delegate* unmanaged[Cdecl]<void*> PathNew;
    public delegate* unmanaged[Cdecl]<void*, void*> PathClone;
    public delegate* unmanaged[Cdecl]<void*, void> PathDestroy;
    public delegate* unmanaged[Cdecl]<void*, void> PathReset;
    public delegate* unmanaged[Cdecl]<void*, void> PathRewind;
    public delegate* unmanaged[Cdecl]<void*, int, void> PathSetFillType;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<void*, int> PathGetFillType;
    public delegate* unmanaged[Cdecl]<void*, int, byte*, int, float*, int, float*, int, void> PathSetVerbsPoints;
    public delegate* unmanaged[Cdecl]<void*, FerroSkiaRectNative*, int, void> PathAddRect;
    public delegate* unmanaged[Cdecl]<void*, FerroSkiaRectNative*, float, float, int, void> PathAddRoundRect;
    public delegate* unmanaged[Cdecl]<void*, FerroSkiaRectNative*, int, void> PathAddOval;
    public delegate* unmanaged[Cdecl]<void*, float, float, float, int, void> PathAddCircle;
    public delegate* unmanaged[Cdecl]<void*, FerroSkiaRectNative*, float, float, void> PathAddArc;
    public delegate* unmanaged[Cdecl]<void*, void*, float, float, int, void> PathAddPath;
    public delegate* unmanaged[Cdecl]<void*, float*, void> PathTransform;
    public delegate* unmanaged[Cdecl]<void*, float, float, void> PathOffset;
    public delegate* unmanaged[Cdecl]<void*, float, float, byte> PathContains;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<void*, FerroSkiaRectNative*, void> PathGetBounds;
    public delegate* unmanaged[Cdecl]<void*, FerroSkiaRectNative*, void> PathComputeTightBounds;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<void*, int> PathPointCount;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<void*, int> PathVerbCount;
    public delegate* unmanaged[Cdecl]<void*, byte*, int, int> PathToSvg;
    public delegate* unmanaged[Cdecl]<byte*, int, void*> PathFromSvg;
    public delegate* unmanaged[Cdecl]<void*, void*, int, void*, byte> PathOp;

    // Data
    public delegate* unmanaged[Cdecl]<byte*, nuint, void*> DataNewCopy;
    public delegate* unmanaged[Cdecl]<void*> DataNewEmpty;
    public delegate* unmanaged[Cdecl]<void*, void> DataDestroy;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<void*, byte*> DataGetPtr;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<void*, nuint> DataGetSize;

    // Image
    public delegate* unmanaged[Cdecl]<FerroSkiaImageInfoNative*, byte*, nuint, void*> ImageFromRasterCopy;
    public delegate* unmanaged[Cdecl]<byte*, nuint, void*> ImageFromEncoded;
    public delegate* unmanaged[Cdecl]<void*, void> ImageDestroy;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<void*, FerroSkiaImageInfoNative*, byte> ImageGetInfo;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<void*, byte**, nuint*, FerroSkiaImageInfoNative*, byte> ImagePeekPixels;
    public delegate* unmanaged[Cdecl]<void*, FerroSkiaImageInfoNative*, byte*, nuint, int, int, byte> ImageReadPixels;
    public delegate* unmanaged[Cdecl]<void*, int, int, void*> ImageEncode;
    public delegate* unmanaged[Cdecl]<void*, FerroSkiaIRectNative*, void*> ImageSubset;
    public delegate* unmanaged[Cdecl]<void*, int, int, FerroSkiaSamplingNative*, float*, void*> ImageToShader;

    // Bitmap
    public delegate* unmanaged[Cdecl]<void*> BitmapNew;
    public delegate* unmanaged[Cdecl]<void*, FerroSkiaImageInfoNative*, nuint, byte> BitmapAllocPixels;
    public delegate* unmanaged[Cdecl]<void*, void> BitmapDestroy;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<void*, FerroSkiaImageInfoNative*, byte> BitmapGetInfo;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<void*, byte*> BitmapGetPixels;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<void*, nuint> BitmapGetRowBytes;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<void*, int, int, uint> BitmapGetPixel;
    public delegate* unmanaged[Cdecl]<void*, uint, void> BitmapErase;
    public delegate* unmanaged[Cdecl]<byte*, nuint, void*> BitmapDecode;
    public delegate* unmanaged[Cdecl]<void*, void*> BitmapToImage;
    public delegate* unmanaged[Cdecl]<void*, int, int, FerroSkiaSamplingNative*, float*, void*> BitmapToShader;

    // Shaders
    public delegate* unmanaged[Cdecl]<void*, void> ShaderDestroy;
    public delegate* unmanaged[Cdecl]<uint, void*> ShaderNewColor;
    public delegate* unmanaged[Cdecl]<float, float, float, float, uint*, float*, int, int, float*, void*> ShaderNewLinearGradient;
    public delegate* unmanaged[Cdecl]<float, float, float, uint*, float*, int, int, float*, void*> ShaderNewRadialGradient;
    public delegate* unmanaged[Cdecl]<float, float, float, float, uint*, float*, int, int, float*, void*> ShaderNewSweepGradient;
    public delegate* unmanaged[Cdecl]<float, float, float, float, float, float, uint*, float*, int, int, float*, void*> ShaderNewTwoPointConicalGradient;
    public delegate* unmanaged[Cdecl]<void*, void*, int, void*> ShaderNewCompose;
    public delegate* unmanaged[Cdecl]<void*, float*, void*> ShaderWithLocalMatrix;

    // Filters & PathEffect
    public delegate* unmanaged[Cdecl]<void*, void> ColorFilterDestroy;
    public delegate* unmanaged[Cdecl]<uint, int, void*> ColorFilterNewBlendMode;
    public delegate* unmanaged[Cdecl]<float*, void*> ColorFilterNewColorMatrix;
    public delegate* unmanaged[Cdecl]<uint, uint, void*> ColorFilterNewLighting;
    public delegate* unmanaged[Cdecl]<void*, void*, void*> ColorFilterNewCompose;
    public delegate* unmanaged[Cdecl]<void*> ColorFilterNewLuma;
    public delegate* unmanaged[Cdecl]<void*, void> ImageFilterDestroy;
    public delegate* unmanaged[Cdecl]<float, float, int, void*, void*> ImageFilterNewBlur;
    public delegate* unmanaged[Cdecl]<float, float, float, float, uint, byte, void*, void*> ImageFilterNewDropShadow;
    public delegate* unmanaged[Cdecl]<float, float, void*, void*> ImageFilterNewOffset;
    public delegate* unmanaged[Cdecl]<void*, void*, void*> ImageFilterNewColorFilter;
    public delegate* unmanaged[Cdecl]<void*, void*, void*> ImageFilterNewCompose;
    public delegate* unmanaged[Cdecl]<void*, void> MaskFilterDestroy;
    public delegate* unmanaged[Cdecl]<int, float, byte, void*> MaskFilterNewBlur;
    public delegate* unmanaged[Cdecl]<void*, void> PathEffectDestroy;
    public delegate* unmanaged[Cdecl]<float*, int, float, void*> PathEffectNewDash;
    public delegate* unmanaged[Cdecl]<float, void*> PathEffectNewCorner;
    public delegate* unmanaged[Cdecl]<float, float, uint, void*> PathEffectNewDiscrete;
    public delegate* unmanaged[Cdecl]<void*, void*, void*> PathEffectNewCompose;
    public delegate* unmanaged[Cdecl]<void*, void*, void*> PathEffectNewSum;

    // Fonts & Text
    public delegate* unmanaged[Cdecl]<void*> TypefaceDefault;
    public delegate* unmanaged[Cdecl]<byte*, int, int, int, int, void*> TypefaceFromFamilyName;
    public delegate* unmanaged[Cdecl]<byte*, nuint, int, void*> TypefaceFromData;
    public delegate* unmanaged[Cdecl]<void*, void> TypefaceDestroy;
    public delegate* unmanaged[Cdecl]<void*, byte*, int, int> TypefaceFamilyName;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<void*, int> TypefaceGlyphCount;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<void*, int> TypefaceUnitsPerEm;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<void*, uint, ushort> TypefaceGetGlyph;
    public delegate* unmanaged[Cdecl]<void*, float, float, float, void*> FontNew;
    public delegate* unmanaged[Cdecl]<void*, void> FontDestroy;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<void*, float, float, float, int, int, byte, byte, byte, void> FontSetProps;
    public delegate* unmanaged[Cdecl]<void*, byte*, int, void*, FerroSkiaRectNative*, float> FontMeasureText;
    public delegate* unmanaged[Cdecl]<void*, FerroSkiaFontMetricsNative*, float> FontGetMetrics;
    public delegate* unmanaged[Cdecl]<void*, byte*, int, ushort*, int, int> FontGetGlyphs;
    public delegate* unmanaged[Cdecl]<void*, ushort*, int, float*, void*, void> FontGetGlyphWidths;
    public delegate* unmanaged[Cdecl]<int> FontMgrFamilyCount;
    public delegate* unmanaged[Cdecl]<int, byte*, int, int> FontMgrFamilyName;
    public delegate* unmanaged[Cdecl]<byte*, int, void*, void*> TextBlobCreate;
    public delegate* unmanaged[Cdecl]<byte*, int, void*, float*, int, void*> TextBlobCreatePositioned;
    public delegate* unmanaged[Cdecl]<void*, void> TextBlobDestroy;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<void*, FerroSkiaRectNative*, void> TextBlobBounds;

    // PictureRecorder & Picture
    public delegate* unmanaged[Cdecl]<void*> PictureRecorderNew;
    public delegate* unmanaged[Cdecl]<void*, void> PictureRecorderDestroy;
    public delegate* unmanaged[Cdecl]<void*, FerroSkiaRectNative*, void*> PictureRecorderBegin;
    public delegate* unmanaged[Cdecl]<void*, void*> PictureRecorderEnd;
    public delegate* unmanaged[Cdecl]<void*, void> PictureDestroy;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<void*, FerroSkiaRectNative*, void> PictureCullRect;

    // Region & ColorSpace
    public delegate* unmanaged[Cdecl]<void*> RegionNew;
    public delegate* unmanaged[Cdecl]<void*, void> RegionDestroy;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<void*, void> RegionSetEmpty;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<void*, FerroSkiaIRectNative*, byte> RegionSetRect;
    public delegate* unmanaged[Cdecl]<void*, void*, void*, byte> RegionSetPath;
    public delegate* unmanaged[Cdecl]<void*, FerroSkiaIRectNative*, int, byte> RegionOpRect;
    public delegate* unmanaged[Cdecl]<void*, void*, int, byte> RegionOpRegion;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<void*, int, int, byte> RegionContains;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<void*, FerroSkiaIRectNative*, void> RegionGetBounds;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<void*, byte> RegionIsEmpty;
    public delegate* unmanaged[Cdecl]<void*> ColorSpaceNewSrgb;
    public delegate* unmanaged[Cdecl]<void*> ColorSpaceNewSrgbLinear;
    public delegate* unmanaged[Cdecl]<void*, void> ColorSpaceDestroy;

    // v2 additions (appended to preserve v1 prefix offsets)
    public delegate* unmanaged[Cdecl]<void*, FerroSkiaRectNative*, float*, int, void> PathAddRrectRadii;
    public delegate* unmanaged[Cdecl]<void*, FerroSkiaRectNative*, float, float, byte, void> PathArcTo;
    public delegate* unmanaged[Cdecl]<void*, float*, int, int> PathGetPoints;
    public delegate* unmanaged[Cdecl]<void*, void*, FerroSkiaSamplingNative*, byte> BitmapScalePixels;
    public delegate* unmanaged[Cdecl]<void*, FerroSkiaRectNative*, float*, FerroSkiaRectNative*, float*, void*, void> CanvasDrawRoundRectDifference;
    public delegate* unmanaged[Cdecl]<void*, void*, int, void> CanvasClipRegion;
    public delegate* unmanaged[Cdecl]<void*, ushort*, int, float*, float, float, void> FontGetGlyphPositions;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<void*, int*, int*, int*, byte> TypefaceGetStyle;
    public delegate* unmanaged[Cdecl]<void*, FerroSkiaRectNative*, byte, void*> PictureRecorderBeginBbh;
}

/// <summary>
/// Resolves and caches the process-wide `FerroSkiaApiTableNative*`.
/// Prefers the unified `ferro_skia_api_table` exported by `libferroui_avalonia.so`
/// when FerroUI.Avalonia is present in-process so Avalonia + SkiaSharp share ONE
/// single Skia C++ build and live `skia_safe::Canvas*` pointers; falls back to
/// standalone `libferroui_skia_capi.so` when used without Avalonia.
/// </summary>
public static unsafe class FerroSkiaNative
{
    private static readonly object s_lock = new();
    private static nint s_apiPtr;
    private static IntPtr s_libHandle;
    private static volatile bool s_probed;
    private static string? s_loadedPath;

    /// <summary>True if the native API table is already loaded without triggering library probing (safe for finalizers).</summary>
    public static bool IsLoaded
    {
        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        get => Volatile.Read(ref s_apiPtr) != 0;
    }

    public static bool IsAvailable
    {
        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        get
        {
            if (Volatile.Read(ref s_apiPtr) != 0) return true;
            EnsureLoaded();
            return Volatile.Read(ref s_apiPtr) != 0;
        }
    }

    public static bool HasV2
    {
        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        get
        {
            var api = Api;
            return api->Version >= 2 && api->StructSize >= (uint)sizeof(FerroSkiaApiTableNative);
        }
    }

    public static string? LoadedLibraryPath => s_loadedPath;

    /// <summary>Returns the canonical portable .NET RID for the current process.</summary>
    public static string CurrentPortableRid
    {
        get
        {
            if (OperatingSystem.IsBrowser())
                return "browser-wasm";

            var arch = RuntimeInformation.ProcessArchitecture switch
            {
                Architecture.X64 => "x64",
                Architecture.Arm64 => "arm64",
                Architecture.Wasm => "wasm",
                _ => "x64",
            };

            if (OperatingSystem.IsWindows()) return $"win-{arch}";
            if (OperatingSystem.IsMacOS()) return $"osx-{arch}";
            if (OperatingSystem.IsAndroid()) return $"android-{arch}";
            if (OperatingSystem.IsIOS())
            {
                var rid = RuntimeInformation.RuntimeIdentifier;
                if (!string.IsNullOrEmpty(rid) && rid.StartsWith("iossimulator", StringComparison.OrdinalIgnoreCase))
                    return $"iossimulator-{arch}";
                return $"ios-{arch}";
            }
            return $"linux-{arch}";
        }
    }

    public static FerroSkiaApiTableNative* Api
    {
        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        get
        {
            nint p = Volatile.Read(ref s_apiPtr);
            if (p != 0) return (FerroSkiaApiTableNative*)p;
            EnsureLoaded();
            p = Volatile.Read(ref s_apiPtr);
            if (p == 0)
            {
                var rid = CurrentPortableRid;
                throw new DllNotFoundException(
                    $"Unable to load FerroUI Skia C ABI (libferroui_avalonia or libferroui_skia_capi) for RID '{rid}'. " +
                    $"Install NuGet package 'FerroUI.SkiaSharp.Native.{rid}' (or umbrella 'FerroUI.SkiaSharp.Native' / 'FerroUI.Avalonia.Native.{rid}') " +
                    $"or set FERROUI_SKIA_LIBRARY.");
            }
            return (FerroSkiaApiTableNative*)p;
        }
    }

    /// <summary>
    /// Binds directly to an already-resolved `FerroSkiaApiTable` pointer (e.g. provided
    /// by `FerroUI.Avalonia.Interop.FerroNative.Api->SkiaApiTable()`), guaranteeing one
    /// unified Skia C++ runtime in-process.
    /// </summary>
    public static bool BindApiTable(IntPtr tablePtr, string? sourceDescription = null)
    {
        if (tablePtr == IntPtr.Zero) return false;
        lock (s_lock)
        {
            // If already bound to a valid API table, never swap out mid-process (handles belong to the loaded Skia build).
            if (s_apiPtr != 0)
                return s_apiPtr == tablePtr;
            var t = (FerroSkiaApiTableNative*)tablePtr;
            if (t->Version < 2 || t->StructSize < (uint)sizeof(FerroSkiaApiTableNative))
                return false;
            s_loadedPath = sourceDescription ?? "unified:ferroui_avalonia";
            Volatile.Write(ref s_apiPtr, tablePtr);
            s_probed = true;
            return true;
        }
    }

    public static void EnsureLoaded()
    {
        if (s_probed) return;
        lock (s_lock)
        {
            if (s_probed) return;
            try
            {
                var ext = OperatingSystem.IsWindows() ? ".dll" : OperatingSystem.IsMacOS() ? ".dylib" : ".so";
                var prefix = OperatingSystem.IsWindows() ? "" : "lib";
                var runtimeRid = RuntimeInformation.RuntimeIdentifier;
                var portableRid = CurrentPortableRid;

                string avaloniaLib = $"{prefix}ferroui_avalonia{ext}";
                string skiaLib = $"{prefix}ferroui_skia_capi{ext}";

                // 1. Explicit env overrides
                var envSkia = Environment.GetEnvironmentVariable("FERROUI_SKIA_LIBRARY");
                if (!string.IsNullOrEmpty(envSkia) && TryLoad(envSkia)) return;

                var envAvalonia = Environment.GetEnvironmentVariable("FERROUI_AVALONIA_LIBRARY");
                if (!string.IsNullOrEmpty(envAvalonia) && TryLoad(envAvalonia)) return;

                // 2. Static-linked NativeAOT / iOS / Browser WASM (__Internal main program symbol)
                if (TryLoadMainProgram()) return;

                // 3. AppContext.BaseDirectory + runtimes/{rid}/native + macOS Frameworks (prefer unified avalonia first!)
                var baseDir = AppContext.BaseDirectory;
                var macAvFw = OperatingSystem.IsMacOS() ? Path.GetFullPath(Path.Combine(baseDir, "..", "Frameworks", avaloniaLib)) : string.Empty;
                var macSkFw = OperatingSystem.IsMacOS() ? Path.GetFullPath(Path.Combine(baseDir, "..", "Frameworks", skiaLib)) : string.Empty;
                string[] candidates =
                [
                    Path.Combine(baseDir, avaloniaLib),
                    Path.Combine(baseDir, "runtimes", runtimeRid, "native", avaloniaLib),
                    Path.Combine(baseDir, "runtimes", portableRid, "native", avaloniaLib),
                    macAvFw,
                    Path.Combine(baseDir, skiaLib),
                    Path.Combine(baseDir, "runtimes", runtimeRid, "native", skiaLib),
                    Path.Combine(baseDir, "runtimes", portableRid, "native", skiaLib),
                    macSkFw,
                ];
                foreach (var c in candidates)
                    if (!string.IsNullOrEmpty(c) && TryLoad(c)) return;

                // 4. Default OS / Android APK / @rpath library search path
                if (TryLoad(avaloniaLib)) return;
                if (TryLoad(skiaLib)) return;

                // 5. Walk up for developer workspace target/{release-unwind,release,dist,debug}
                var dir = new DirectoryInfo(baseDir);
                for (int i = 0; i < 10 && dir != null; i++, dir = dir.Parent)
                {
                    foreach (var profile in new[] { "release-unwind", "release", "dist", "debug" })
                    {
                        if (TryLoad(Path.Combine(dir.FullName, "target", profile, avaloniaLib))) return;
                        if (TryLoad(Path.Combine(dir.FullName, "target", profile, skiaLib))) return;
                    }
                }
            }
            finally
            {
                // Publish s_probed ONLY after s_apiPtr is fully published!
                s_probed = true;
            }
        }
    }

    private static bool TryLoadMainProgram()
    {
        try
        {
            var main = NativeLibrary.GetMainProgramHandle();
            if (main == IntPtr.Zero) return false;
            if (!NativeLibrary.TryGetExport(main, "ferro_skia_api_table", out var sym))
                return false;
            var getTable = (delegate* unmanaged[Cdecl]<FerroSkiaApiTableNative*>)sym;
            var table = getTable();
            if (table == null || table->Version < 2 || table->StructSize < (uint)sizeof(FerroSkiaApiTableNative))
                return false;
            s_loadedPath = "__Internal";
            Volatile.Write(ref s_apiPtr, (nint)table);
            return true;
        }
        catch
        {
            return false;
        }
    }

    private static bool TryLoad(string path)
    {
        try
        {
            if (Path.IsPathRooted(path) && !File.Exists(path))
                return false;
            if (!NativeLibrary.TryLoad(path, out var handle))
                return false;
            if (!NativeLibrary.TryGetExport(handle, "ferro_skia_api_table", out var sym))
            {
                NativeLibrary.Free(handle);
                return false;
            }
            var getTable = (delegate* unmanaged[Cdecl]<FerroSkiaApiTableNative*>)sym;
            var table = getTable();
            if (table == null || table->Version < 2 || table->StructSize < (uint)sizeof(FerroSkiaApiTableNative))
            {
                NativeLibrary.Free(handle);
                return false;
            }
            s_libHandle = handle;
            s_loadedPath = path;
            Volatile.Write(ref s_apiPtr, (nint)table);
            return true;
        }
        catch
        {
            return false;
        }
    }
}
