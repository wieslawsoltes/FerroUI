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

    /// <summary>
    /// Fast 2-instruction comparison of all non-color fields (`Flags`, `StrokeWidth`, `StrokeMiter`).
    /// When true and only `Color` changed, `FerroSkiaRing v2` emits a compact 4-byte `FlagColorOnly` delta!
    /// </summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public readonly bool NonColorEquals(in FerroSkiaInlinePaintNative other) =>
        Flags == other.Flags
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
public struct FerroSkiaVariationAxisNative
{
    public uint Tag;
    public float Min;
    public float Def;
    public float Max;
    public byte Hidden;
    public byte Pad0;
    public byte Pad1;
    public byte Pad2;
}

[StructLayout(LayoutKind.Sequential)]
public struct FerroSkiaVariationCoordNative
{
    public uint Axis;
    public float Value;
}

[StructLayout(LayoutKind.Sequential)]
public struct FerroSkiaPaletteOverrideNative
{
    public ushort Index;
    public ushort Pad;
    public uint Color;
}

[StructLayout(LayoutKind.Sequential)]
public struct FerroSkiaRuntimeUniformInfoNative
{
    public int Offset;
    public int SizeInBytes;
    public int Count;
    public int UniformType;
    public uint Flags;
}

[StructLayout(LayoutKind.Sequential)]
public struct FerroSkiaGraphiteContextOptionsNative
{
    public byte DisableDriverCorrectnessWorkarounds;
    public byte RequireOrderedRecordings;
    public byte SetBackendLabels;
    public byte Pad;
    public int InternalMultisampleCount;
    public long GpuBudgetInBytes;
}

[StructLayout(LayoutKind.Sequential)]
public struct FerroSkiaGraphiteVkTextureInfoNative
{
    public int SampleCount;
    public byte Mipmapped;
    public byte Pad0;
    public byte Pad1;
    public byte Pad2;
    public uint Flags;
    public int Format;
    public int ImageTiling;
    public uint ImageUsageFlags;
    public int SharingMode;
    public uint AspectMask;
}

[StructLayout(LayoutKind.Sequential)]
public unsafe struct FerroSkiaGraphiteDawnBackendContextNative
{
    public void* Instance;
    public void* Device;
    public void* Queue;
    public byte NonYielding;
    public byte Pad0;
    public byte Pad1;
    public byte Pad2;
    public uint Pad3;
}

[StructLayout(LayoutKind.Sequential)]
public struct FerroSkiaGraphiteDawnTextureInfoNative
{
    public byte SampleCount;
    public byte Mipmapped;
    public byte Pad0;
    public byte Pad1;
    public uint Format;
    public uint ViewFormat;
    public uint Aspect;
    public ulong Usage;
    public uint Slice;
    public uint Pad2;
}

[StructLayout(LayoutKind.Sequential)]
public unsafe struct FerroSkiaGraphiteInsertInfoNative
{
    public void* Recording;
    public void* TargetSurface;
    public int TargetTranslationX;
    public int TargetTranslationY;
    public FerroSkiaIRectNative TargetClip;
}

[StructLayout(LayoutKind.Sequential)]
public struct FerroSkiaGraphiteSubmitInfoNative
{
    public byte Sync;
    public byte MarkBoundary;
    public byte Pad0;
    public byte Pad1;
    public uint Pad2;
    public ulong FrameId;
}

[StructLayout(LayoutKind.Sequential)]
public struct FerroSkiaTransferFnNative
{
    public float G;
    public float A;
    public float B;
    public float C;
    public float D;
    public float E;
    public float F;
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
/// Versioned C ABI function-pointer table mirroring `FerroSkiaApiTable` (v3) in
/// `bindings/skia/native/src/api_table.rs`. Covers SkiaSharp v3, SkiaSharp v4,
/// Ganesh GPU, and Skia Graphite GPU in one zero-overhead native function table.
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

    // v2 additions
    public delegate* unmanaged[Cdecl]<void*, FerroSkiaRectNative*, float*, int, void> PathAddRrectRadii;
    public delegate* unmanaged[Cdecl]<void*, FerroSkiaRectNative*, float, float, byte, void> PathArcTo;
    public delegate* unmanaged[Cdecl]<void*, float*, int, int> PathGetPoints;
    public delegate* unmanaged[Cdecl]<void*, void*, FerroSkiaSamplingNative*, byte> BitmapScalePixels;
    public delegate* unmanaged[Cdecl]<void*, FerroSkiaRectNative*, float*, FerroSkiaRectNative*, float*, void*, void> CanvasDrawRoundRectDifference;
    public delegate* unmanaged[Cdecl]<void*, void*, int, void> CanvasClipRegion;
    public delegate* unmanaged[Cdecl]<void*, ushort*, int, float*, float, float, void> FontGetGlyphPositions;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<void*, int*, int*, int*, byte> TypefaceGetStyle;
    public delegate* unmanaged[Cdecl]<void*, FerroSkiaRectNative*, byte, void*> PictureRecorderBeginBbh;

    // ============================================================================================
    // v3 additions: Full SkiaSharp v3 & v4 + Ganesh GPU + Skia Graphite GPU
    // ============================================================================================

    // RuntimeEffect (SkSL)
    public delegate* unmanaged[Cdecl]<byte*, int, byte*, int, void*> RuntimeEffectMakeShader;
    public delegate* unmanaged[Cdecl]<byte*, int, byte*, int, void*> RuntimeEffectMakeColorFilter;
    public delegate* unmanaged[Cdecl]<byte*, int, byte*, int, void*> RuntimeEffectMakeBlender;
    public delegate* unmanaged[Cdecl]<void*, void> RuntimeEffectDestroy;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<void*, nuint> RuntimeEffectUniformSize;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<void*, int> RuntimeEffectUniformCount;
    public delegate* unmanaged[Cdecl]<void*, int, FerroSkiaRuntimeUniformInfoNative*, byte*, int, int> RuntimeEffectUniformInfo;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<void*, int> RuntimeEffectChildCount;
    public delegate* unmanaged[Cdecl]<void*, int, int*, byte*, int, int> RuntimeEffectChildName;
    public delegate* unmanaged[Cdecl]<void*, byte*, nuint, int*, void**, int, float*, void*> RuntimeEffectBuildShader;
    public delegate* unmanaged[Cdecl]<void*, byte*, nuint, int*, void**, int, void*> RuntimeEffectBuildColorFilter;
    public delegate* unmanaged[Cdecl]<void*, byte*, nuint, int*, void**, int, void*> RuntimeEffectBuildBlender;

    // Blender & Paint extras
    public delegate* unmanaged[Cdecl]<int, void*> BlenderNewMode;
    public delegate* unmanaged[Cdecl]<float, float, float, float, byte, void*> BlenderNewArithmetic;
    public delegate* unmanaged[Cdecl]<void*, void> BlenderDestroy;
    public delegate* unmanaged[Cdecl]<void*, void*, void> PaintSetBlender;
    public delegate* unmanaged[Cdecl]<void*, void*, void*, FerroSkiaRectNative*, float, byte> PaintGetFillPath;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<void*, FerroSkiaRectNative*, FerroSkiaRectNative*, void> PaintComputeFastBounds;

    // Vertices
    public delegate* unmanaged[Cdecl]<int, float*, float*, uint*, int, ushort*, int, void*> VerticesNewCopy;
    public delegate* unmanaged[Cdecl]<void*, void> VerticesDestroy;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<void*, FerroSkiaRectNative*, void> VerticesBounds;

    // Path extras & PathMeasure
    public delegate* unmanaged[Cdecl]<void*, void*, byte> PathSimplify;
    public delegate* unmanaged[Cdecl]<void*, void*, byte> PathAsWinding;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<void*, byte> PathIsConvex;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<void*, FerroSkiaRectNative*, byte> PathIsRect;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<void*, FerroSkiaRectNative*, byte> PathIsOval;
    public delegate* unmanaged[Cdecl]<void*, byte*, int, int> PathGetVerbs;
    public delegate* unmanaged[Cdecl]<void*, float, float, float, int, int, float, float, void> PathArcToRotated;
    public delegate* unmanaged[Cdecl]<void*, float, float, float, float, float, void> PathArcToTangent;
    public delegate* unmanaged[Cdecl]<void*, byte, float, void*> PathMeasureNew;
    public delegate* unmanaged[Cdecl]<void*, void> PathMeasureDestroy;
    public delegate* unmanaged[Cdecl]<void*, void*, byte, void> PathMeasureSetPath;
    public delegate* unmanaged[Cdecl]<void*, float> PathMeasureLength;
    public delegate* unmanaged[Cdecl]<void*, byte> PathMeasureIsClosed;
    public delegate* unmanaged[Cdecl]<void*, byte> PathMeasureNextContour;
    public delegate* unmanaged[Cdecl]<void*, float, float*, float*, float*, float*, byte> PathMeasurePosTan;
    public delegate* unmanaged[Cdecl]<void*, float, uint, float*, byte> PathMeasureMatrix;
    public delegate* unmanaged[Cdecl]<void*, float, float, void*, byte, byte> PathMeasureSegment;

    // Extended Shaders / ColorFilters / ImageFilters / MaskFilters / PathEffects
    public delegate* unmanaged[Cdecl]<void*> ShaderNewEmpty;
    public delegate* unmanaged[Cdecl]<byte, float, float, int, float, int, int, void*> ShaderNewPerlinNoise;
    public delegate* unmanaged[Cdecl]<void*, void*, void*, void*> ShaderNewBlender;
    public delegate* unmanaged[Cdecl]<void*, void*, void*> ShaderWithColorFilter;
    public delegate* unmanaged[Cdecl]<uint*, void*> ColorFilterNewOverdraw;
    public delegate* unmanaged[Cdecl]<byte, int, float, void*> ColorFilterNewHighContrast;
    public delegate* unmanaged[Cdecl]<byte*, void*> ColorFilterNewTable;
    public delegate* unmanaged[Cdecl]<byte*, byte*, byte*, byte*, void*> ColorFilterNewTableArgb;
    public delegate* unmanaged[Cdecl]<void*> ColorFilterNewLinearToSrgb;
    public delegate* unmanaged[Cdecl]<void*> ColorFilterNewSrgbToLinear;
    public delegate* unmanaged[Cdecl]<float, void*, void*, void*> ColorFilterNewLerp;
    public delegate* unmanaged[Cdecl]<FerroSkiaRectNative*, int, void*, void*> ImageFilterNewCrop;
    public delegate* unmanaged[Cdecl]<void*> ImageFilterNewEmpty;
    public delegate* unmanaged[Cdecl]<byte, float, float, void*, FerroSkiaRectNative*, void*> ImageFilterNewMorphology;
    public delegate* unmanaged[Cdecl]<int, void*, void*, FerroSkiaRectNative*, void*> ImageFilterNewBlend;
    public delegate* unmanaged[Cdecl]<float, float, float, float, byte, void*, void*, FerroSkiaRectNative*, void*> ImageFilterNewArithmetic;
    public delegate* unmanaged[Cdecl]<void**, int, FerroSkiaRectNative*, void*> ImageFilterNewMerge;
    public delegate* unmanaged[Cdecl]<int, int, float*, float, float, int, int, int, byte, void*, FerroSkiaRectNative*, void*> ImageFilterNewMatrixConvolution;
    public delegate* unmanaged[Cdecl]<FerroSkiaRectNative*, FerroSkiaRectNative*, void*, void*> ImageFilterNewTile;
    public delegate* unmanaged[Cdecl]<void*, byte, FerroSkiaRectNative*, void*> ImageFilterNewShader;
    public delegate* unmanaged[Cdecl]<void*, FerroSkiaRectNative*, FerroSkiaRectNative*, FerroSkiaSamplingNative*, void*> ImageFilterNewImage;
    public delegate* unmanaged[Cdecl]<void*, FerroSkiaRectNative*, void*> ImageFilterNewPicture;
    public delegate* unmanaged[Cdecl]<int, int, float, void*, void*, FerroSkiaRectNative*, void*> ImageFilterNewDisplacement;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<void*, FerroSkiaRectNative*, FerroSkiaRectNative*, void> ImageFilterComputeFastBounds;
    public delegate* unmanaged[Cdecl]<void*, void*> MaskFilterNewShader;
    public delegate* unmanaged[Cdecl]<float, float, byte, void*> PathEffectNewTrim;
    public delegate* unmanaged[Cdecl]<void*, float, float, int, void*> PathEffectNew1DPath;
    public delegate* unmanaged[Cdecl]<float, float*, void*> PathEffectNew2DLine;
    public delegate* unmanaged[Cdecl]<float*, void*, void*> PathEffectNew2DPath;

    // ColorSpace v3/v4
    public delegate* unmanaged[Cdecl]<int, int, void*> ColorSpaceNewCicp;
    public delegate* unmanaged[Cdecl]<byte*, nuint, void*> ColorSpaceNewIcc;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<void*, byte> ColorSpaceIsSrgb;
    public delegate* unmanaged[Cdecl]<void*, void*> ColorSpaceToLinearGamma;
    public delegate* unmanaged[Cdecl]<void*, void*> ColorSpaceToSrgbGamma;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<void*, void*, byte> ColorSpaceEquals;
    public delegate* unmanaged[Cdecl]<void*, void*> ColorSpaceSerialize;
    public delegate* unmanaged[Cdecl]<byte*, nuint, void*> ColorSpaceDeserialize;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<void*, FerroSkiaTransferFnNative*, byte> ColorSpaceTransferFn;

    // Variable Fonts, Typeface tables, Font::get_path, TextBlobBuilder runs
    public delegate* unmanaged[Cdecl]<void*, int, FerroSkiaVariationCoordNative*, int, int, FerroSkiaPaletteOverrideNative*, int, void*> TypefaceCloneWithArgs;
    public delegate* unmanaged[Cdecl]<void*, FerroSkiaVariationAxisNative*, int, int> TypefaceVariationParams;
    public delegate* unmanaged[Cdecl]<void*, FerroSkiaVariationCoordNative*, int, int> TypefaceVariationPosition;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<void*, byte> TypefaceIsFixedPitch;
    public delegate* unmanaged[Cdecl]<void*, uint*, int, int> TypefaceTableTags;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<void*, uint, nuint> TypefaceGetTableSize;
    public delegate* unmanaged[Cdecl]<void*, uint, byte*, nuint, nuint> TypefaceGetTableData;
    public delegate* unmanaged[Cdecl]<void*, ushort, void*> FontGetGlyphPath;
    public delegate* unmanaged[Cdecl]<void*, ushort*, float*, int, void*> TextBlobCreateFromGlyphsPos;
    public delegate* unmanaged[Cdecl]<void*, ushort*, float*, float, int, void*> TextBlobCreateFromGlyphsHPos;
    public delegate* unmanaged[Cdecl]<void*, ushort*, float*, int, void*> TextBlobCreateFromGlyphsRSXform;

    // Codec & direct Pixmap ops
    public delegate* unmanaged[Cdecl]<byte*, nuint, void*> CodecFromData;
    public delegate* unmanaged[Cdecl]<void*, void> CodecDestroy;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<void*, FerroSkiaImageInfoNative*, byte> CodecGetInfo;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<void*, int> CodecGetOrigin;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<void*, int> CodecGetEncodedFormat;
    public delegate* unmanaged[Cdecl]<void*, int> CodecGetFrameCount;
    public delegate* unmanaged[Cdecl]<void*, int> CodecGetRepetitionCount;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<void*, float, int*, int*, void> CodecGetScaledDimensions;
    public delegate* unmanaged[Cdecl]<void*, FerroSkiaImageInfoNative*, byte*, nuint, int, int> CodecGetPixels;
    public delegate* unmanaged[Cdecl]<byte*, nuint, FerroSkiaImageInfoNative*, byte> CodecDecodeBounds;
    public delegate* unmanaged[Cdecl]<FerroSkiaImageInfoNative*, byte*, nuint, FerroSkiaImageInfoNative*, byte*, nuint, int, int, byte> PixmapReadPixels;
    public delegate* unmanaged[Cdecl]<FerroSkiaImageInfoNative*, byte*, nuint, FerroSkiaImageInfoNative*, byte*, nuint, FerroSkiaSamplingNative*, byte> PixmapScalePixels;
    public delegate* unmanaged[Cdecl]<FerroSkiaImageInfoNative*, byte*, nuint, int, int, void*> PixmapEncode;

    // PDF Document
    public delegate* unmanaged[Cdecl]<byte*, byte*, float, void*> DocumentPdfNew;
    public delegate* unmanaged[Cdecl]<void*, float, float, FerroSkiaRectNative*, void*> DocumentBeginPage;
    public delegate* unmanaged[Cdecl]<void*, void> DocumentEndPage;
    public delegate* unmanaged[Cdecl]<void*, void*> DocumentClose;
    public delegate* unmanaged[Cdecl]<void*, void> DocumentAbort;
    public delegate* unmanaged[Cdecl]<void*, void> DocumentDestroy;

    // Data / Surface / Image / Picture / Canvas / Graphics extras
    public delegate* unmanaged[Cdecl]<void*, nuint, nuint, void*> DataSubset;
    public delegate* unmanaged[Cdecl]<void*, void*, float, float, FerroSkiaSamplingNative*, void*, void> SurfaceDraw;
    public delegate* unmanaged[Cdecl]<void*, FerroSkiaImageInfoNative*, byte*, nuint, FerroSkiaSamplingNative*, byte> ImageScalePixels;
    public delegate* unmanaged[Cdecl]<void*, void*> ImageEncodedData;
    public delegate* unmanaged[Cdecl]<void*, int, int, float*, void*, void*, void*> ImageFromPicture;
    public delegate* unmanaged[Cdecl]<void*, void*, FerroSkiaIRectNative*, FerroSkiaIRectNative*, FerroSkiaIRectNative*, int*, int*, void*> ImageApplyFilter;
    public delegate* unmanaged[Cdecl]<void*, void*> PictureSerialize;
    public delegate* unmanaged[Cdecl]<byte*, nuint, void*> PictureDeserialize;
    public delegate* unmanaged[Cdecl]<void*, int, int, int, float*, FerroSkiaRectNative*, void*> PictureToShader;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<void*, nuint> PictureApproxBytes;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<void*, byte, int> PictureApproxOps;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<void*, byte> CanvasIsClipEmpty;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<void*, byte> CanvasIsClipRect;
    public delegate* unmanaged[Cdecl]<void*, void*, float*, FerroSkiaRectNative*, uint*, int, int, FerroSkiaSamplingNative*, FerroSkiaRectNative*, void*, void> CanvasDrawAtlas;
    public delegate* unmanaged[Cdecl]<void*, float*, uint*, float*, int, void*, void> CanvasDrawPatch;
    public delegate* unmanaged[Cdecl]<void> GraphicsPurgeFontCache;
    public delegate* unmanaged[Cdecl]<void> GraphicsPurgeResourceCache;
    public delegate* unmanaged[Cdecl]<void> GraphicsPurgeAllCaches;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<nuint> GraphicsFontCacheUsed;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<nuint> GraphicsFontCacheLimit;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<nuint, nuint> GraphicsSetFontCacheLimit;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<int> GraphicsFontCacheCountUsed;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<int> GraphicsFontCacheCountLimit;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<int, int> GraphicsSetFontCacheCountLimit;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<nuint> GraphicsResourceCacheUsed;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<nuint> GraphicsResourceCacheLimit;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<nuint, nuint> GraphicsSetResourceCacheLimit;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<nuint> GraphicsResourceCacheSingleLimit;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<nuint, nuint> GraphicsSetResourceCacheSingleLimit;

    // Ganesh GPU (v3 & v4)
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<uint> GaneshBackendsMask;
    public delegate* unmanaged[Cdecl]<void*> GrGlInterfaceNewNative;
    public delegate* unmanaged[Cdecl]<void*, delegate* unmanaged[Cdecl]<void*, byte*, void*>, void*> GrGlInterfaceNewLoadWith;
    public delegate* unmanaged[Cdecl]<void*, void> GrGlInterfaceDestroy;
    public delegate* unmanaged[Cdecl]<void*, byte> GrGlInterfaceValidate;
    public delegate* unmanaged[Cdecl]<void*, byte*, int, byte> GrGlInterfaceHasExtension;
    public delegate* unmanaged[Cdecl]<void*, void*> GrContextMakeGl;
    public delegate* unmanaged[Cdecl]<void*, void> GrContextDestroy;
    public delegate* unmanaged[Cdecl]<void*, byte, void> GrContextFlushAndSubmit;
    public delegate* unmanaged[Cdecl]<void*, void*, byte, void> GrContextFlushImage;
    public delegate* unmanaged[Cdecl]<void*, void*, byte, byte, void> GrContextFlushSurface;
    public delegate* unmanaged[Cdecl]<void*, void> GrContextCheckAsyncWork;
    public delegate* unmanaged[Cdecl]<void*, uint, void> GrContextReset;
    public delegate* unmanaged[Cdecl]<void*, void> GrContextAbandon;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<void*, byte> GrContextIsAbandoned;
    public delegate* unmanaged[Cdecl]<void*, long, void> GrContextPurgeResources;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<void*, nuint> GrContextGetCacheLimit;
    public delegate* unmanaged[Cdecl]<void*, nuint, void> GrContextSetCacheLimit;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<void*, int*, nuint*, void> GrContextGetCacheUsage;
    public delegate* unmanaged[Cdecl]<int, int, byte, uint, uint, uint, void*> GrBackendTextureNewGl;
    public delegate* unmanaged[Cdecl]<void*, void> GrBackendTextureDestroy;
    public delegate* unmanaged[Cdecl]<int, int, int, int, uint, uint, void*> GrBackendRtNewGl;
    public delegate* unmanaged[Cdecl]<void*, void> GrBackendRtDestroy;
    public delegate* unmanaged[Cdecl]<void*, byte, FerroSkiaImageInfoNative*, int, int, void*> SurfaceNewGaneshRt;
    public delegate* unmanaged[Cdecl]<void*, void*, int, int, void*, void*> SurfaceWrapGaneshRt;
    public delegate* unmanaged[Cdecl]<void*, void*, int, int, int, void*, void*> SurfaceWrapGaneshTex;
    public delegate* unmanaged[Cdecl]<void*, void*, int, int, int, void*, void*> ImageFromGaneshTex;

    // Skia Graphite GPU (v4)
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<int, byte> GraphiteIsBackendAvailable;
    public delegate* unmanaged[Cdecl]<void*, void*, FerroSkiaGraphiteContextOptionsNative*, void*> GraphiteContextMakeMetal;
    public delegate* unmanaged[Cdecl]<void*, FerroSkiaGraphiteContextOptionsNative*, void*> GraphiteContextMakeVulkan;
    public delegate* unmanaged[Cdecl]<void*, void> GraphiteContextDestroy;
    public delegate* unmanaged[Cdecl]<void*, long, byte, void*> GraphiteContextMakeRecorder;
    public delegate* unmanaged[Cdecl]<void*, FerroSkiaGraphiteInsertInfoNative*, int> GraphiteContextInsertRecording;
    public delegate* unmanaged[Cdecl]<void*, FerroSkiaGraphiteSubmitInfoNative*, byte> GraphiteContextSubmit;
    public delegate* unmanaged[Cdecl]<void*, void> GraphiteContextCheckAsyncWork;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<void*, byte> GraphiteContextIsDeviceLost;
    public delegate* unmanaged[Cdecl]<void*, void*, void> GraphiteContextDeleteBackendTexture;
    public delegate* unmanaged[Cdecl]<void*, long, void> GraphiteContextPerformDeferredCleanup;
    public delegate* unmanaged[Cdecl]<void*, void*, FerroSkiaImageInfoNative*, byte*, nuint, int, int, byte> GraphiteContextReadPixels;
    public delegate* unmanaged[Cdecl]<void*, void> GraphiteRecorderDestroy;
    public delegate* unmanaged[Cdecl]<void*, void*> GraphiteRecorderSnap;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<void*, int> GraphiteRecorderBackend;
    public delegate* unmanaged[Cdecl]<void*, FerroSkiaImageInfoNative*, void*, void*> GraphiteRecorderMakeDeferredCanvas;
    public delegate* unmanaged[Cdecl]<void*, long, void> GraphiteRecorderPerformDeferredCleanup;
    public delegate* unmanaged[Cdecl]<void*, void> GraphiteRecordingDestroy;
    public delegate* unmanaged[Cdecl]<int, int, void*, void*> GraphiteBackendTextureMakeMetal;
    public delegate* unmanaged[Cdecl]<int, int, FerroSkiaGraphiteVkTextureInfoNative*, uint, uint, ulong, void*> GraphiteBackendTextureMakeVulkan;
    public delegate* unmanaged[Cdecl]<void*, void> GraphiteBackendTextureDestroy;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<void*, byte> GraphiteBackendTextureIsValid;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<void*, int*, int*, void> GraphiteBackendTextureDimensions;
    public delegate* unmanaged[Cdecl]<void*, void*> GraphiteBackendTextureInfo;
    public delegate* unmanaged[Cdecl]<void*, void> GraphiteTextureInfoDestroy;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<void*, byte> GraphiteTextureInfoIsValid;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<void*, int> GraphiteTextureInfoBackend;
    public delegate* unmanaged[Cdecl]<void*, FerroSkiaImageInfoNative*, byte, byte*, void*> GraphiteSurfaceRenderTarget;
    public delegate* unmanaged[Cdecl]<void*, void*, int, void*, void*> GraphiteSurfaceWrapBackendTexture;
    public delegate* unmanaged[Cdecl]<void*, byte, FerroSkiaIRectNative*, byte, void*> GraphiteSurfaceAsImage;
    public delegate* unmanaged[Cdecl]<void*, void*, int, int, void*, void*> GraphiteImageWrapTexture;
    public delegate* unmanaged[Cdecl]<void*, void*, FerroSkiaIRectNative*, void*> GraphiteImageTextureFromImage;

    // Skia Graphite Dawn (WebGPU) extensions (v3 append-only)
    public delegate* unmanaged[Cdecl]<FerroSkiaGraphiteDawnBackendContextNative*, FerroSkiaGraphiteContextOptionsNative*, void*> GraphiteContextMakeDawn;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<void*, byte> GraphiteContextHasUnfinishedGpuWork;
    public delegate* unmanaged[Cdecl]<void*, void*> GraphiteBackendTextureMakeDawn;
    public delegate* unmanaged[Cdecl]<int, int, FerroSkiaGraphiteDawnTextureInfoNative*, void*, void*> GraphiteBackendTextureMakeDawnWithInfo;
    public delegate* unmanaged[Cdecl]<int, int, FerroSkiaGraphiteDawnTextureInfoNative*, void*, void*> GraphiteBackendTextureMakeDawnView;
}

/// <summary>
/// Resolves and caches the process-wide `FerroSkiaApiTableNative*`.
/// Prefers the unified `ferro_skia_api_table` exported by `libferroui_dotnet.so`
/// when FerroUI.DotNet is present in-process so FerroUI.DotNet + SkiaSharp share ONE
/// single Skia C++ build and live `skia_safe::Canvas*` pointers; falls back to
/// standalone `libferroui_skia_capi.so` when used standalone.
/// </summary>
public static unsafe class FerroSkiaNative
{
    private static readonly object s_lock = new();
    private static nint s_apiPtr;
    private static IntPtr s_libHandle;
    private static volatile bool s_probed;
    private static string? s_loadedPath;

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
            return api->Version >= 2;
        }
    }

    /// <summary>The size of the table before the functions of Dawn.</summary>
    private static readonly uint s_v3BaseSize = ComputeV3BaseSize();

    private static uint ComputeV3BaseSize()
    {
        FerroSkiaApiTableNative table = default;
        return (uint)((byte*)&table.GraphiteContextMakeDawn - (byte*)&table);
    }

    private static uint V3BaseSize
    {
        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        get => s_v3BaseSize;
    }

    public static bool HasV3
    {
        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        get
        {
            var api = Api;
            return api->Version >= 3 && api->StructSize >= V3BaseSize;
        }
    }

    public static bool HasGraphiteDawn
    {
        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        get
        {
            var api = Api;
            return api->Version >= 3 && api->StructSize >= (uint)sizeof(FerroSkiaApiTableNative);
        }
    }

    public static string? LoadedLibraryPath => s_loadedPath;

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
                Architecture.Arm => "arm",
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
                    $"Unable to load FerroUI Skia C ABI v3 (libferroui_dotnet or libferroui_skia_capi) for RID '{rid}'. " +
                    $"Install NuGet package 'FerroUI.SkiaSharp.Native.{rid}' (or umbrella 'FerroUI.SkiaSharp.Native' / 'FerroUI.DotNet.Native.{rid}') " +
                    $"or set FERROUI_SKIA_LIBRARY.");
            }
            return (FerroSkiaApiTableNative*)p;
        }
    }

    public static bool BindApiTable(IntPtr tablePtr, string? sourceDescription = null)
    {
        if (tablePtr == IntPtr.Zero) return false;
        lock (s_lock)
        {
            if (s_apiPtr != 0)
                return s_apiPtr == tablePtr;
            var t = (FerroSkiaApiTableNative*)tablePtr;
            if (t->Version < 3 || t->StructSize < (uint)sizeof(FerroSkiaApiTableNative))
                return false;
            s_loadedPath = sourceDescription ?? "unified:ferroui_dotnet";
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
                if (IsLinked)
                {
                    BindApiTable((IntPtr)ferro_skia_api_table(), "__Internal");
                    return;
                }
                // FerroUI.DotNet in this process says where the table of its Skia is.
                if (AppContext.GetData("FerroUI.SkiaApiTable") is nint shared && BindApiTable(shared, "unified:libferroui_dotnet")) return;

                var ext = OperatingSystem.IsWindows() ? ".dll" : OperatingSystem.IsMacOS() ? ".dylib" : ".so";
                var prefix = OperatingSystem.IsWindows() ? "" : "lib";
                var runtimeRid = RuntimeInformation.RuntimeIdentifier;
                var portableRid = CurrentPortableRid;

                string dotnetLib = $"{prefix}ferroui_dotnet{ext}";
                string skiaLib = $"{prefix}ferroui_skia_capi{ext}";

                var envSkia = Environment.GetEnvironmentVariable("FERROUI_SKIA_LIBRARY");
                if (!string.IsNullOrEmpty(envSkia) && TryLoad(envSkia)) return;

                var envDotNet = Environment.GetEnvironmentVariable("FERROUI_DOTNET_LIBRARY");
                if (!string.IsNullOrEmpty(envDotNet) && TryLoad(envDotNet)) return;

                if (TryLoadMainProgram()) return;

                var baseDir = AppContext.BaseDirectory;
                var macDnFw = OperatingSystem.IsMacOS() ? Path.GetFullPath(Path.Combine(baseDir, "..", "Frameworks", dotnetLib)) : string.Empty;
                var macSkFw = OperatingSystem.IsMacOS() ? Path.GetFullPath(Path.Combine(baseDir, "..", "Frameworks", skiaLib)) : string.Empty;
                string[] candidates =
                [
                    Path.Combine(baseDir, dotnetLib),
                    Path.Combine(baseDir, "runtimes", runtimeRid, "native", dotnetLib),
                    Path.Combine(baseDir, "runtimes", portableRid, "native", dotnetLib),
                    macDnFw,
                    Path.Combine(baseDir, skiaLib),
                    Path.Combine(baseDir, "runtimes", runtimeRid, "native", skiaLib),
                    Path.Combine(baseDir, "runtimes", portableRid, "native", skiaLib),
                    macSkFw,
                ];
                foreach (var c in candidates)
                    if (!string.IsNullOrEmpty(c) && TryLoad(c)) return;

                if (TryLoad(dotnetLib)) return;
                if (TryLoad(skiaLib)) return;

                var dir = new DirectoryInfo(baseDir);
                for (int i = 0; i < 10 && dir != null; i++, dir = dir.Parent)
                {
                    foreach (var profile in new[] { "release-unwind", "release", "dist", "debug" })
                    {
                        if (TryLoad(Path.Combine(dir.FullName, "target", profile, dotnetLib))) return;
                        if (TryLoad(Path.Combine(dir.FullName, "target", profile, skiaLib))) return;
                    }
                }
            }
            finally
            {
                s_probed = true;
            }
        }
    }

    /// <summary>Whether the library of FerroUI.DotNet is linked into the program (`FerroUI.DotNet.Deploy.targets`): what compiles
    /// the program ahead of time puts the value in place of this.</summary>
    [System.Diagnostics.CodeAnalysis.FeatureSwitchDefinition("FerroUI.DotNet.IsLinked")]
    private static bool IsLinked => false;

    [DllImport("ferroui_dotnet", ExactSpelling = true)]
    private static extern FerroSkiaApiTableNative* ferro_skia_api_table();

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
            if (table == null || table->Version < 3 || table->StructSize < (uint)sizeof(FerroSkiaApiTableNative))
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
            if (table == null || table->Version < 3 || table->StructSize < (uint)sizeof(FerroSkiaApiTableNative))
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
