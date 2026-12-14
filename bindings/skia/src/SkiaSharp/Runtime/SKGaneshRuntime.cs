#nullable enable
using System;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text;
using FerroUI.SkiaSharp.Interop;

namespace SkiaSharp
{
    public partial struct GRVkYcbcrComponents : IEquatable<GRVkYcbcrComponents>
    {
        public uint R { get; set; }
        public uint G { get; set; }
        public uint B { get; set; }
        public uint A { get; set; }

        public bool Equals(GRVkYcbcrComponents obj) => R == obj.R && G == obj.G && B == obj.B && A == obj.A;
        public override bool Equals(object? obj) => obj is GRVkYcbcrComponents c && Equals(c);
        public override int GetHashCode() => HashCode.Combine(R, G, B, A);
        public static bool operator ==(GRVkYcbcrComponents left, GRVkYcbcrComponents right) => left.Equals(right);
        public static bool operator !=(GRVkYcbcrComponents left, GRVkYcbcrComponents right) => !left.Equals(right);
    }

    public partial struct GRVkYcbcrConversionInfo : IEquatable<GRVkYcbcrConversionInfo>
    {
        public uint Format { get; set; }
        public ulong ExternalFormat { get; set; }
        public uint YcbcrModel { get; set; }
        public uint YcbcrRange { get; set; }
        public uint XChromaOffset { get; set; }
        public uint YChromaOffset { get; set; }
        public uint ChromaFilter { get; set; }
        public uint ForceExplicitReconstruction { get; set; }
        public GRVkYcbcrComponents Components { get; set; }
        public bool SamplerFilterMustMatchChromaFilter { get; set; }
        public bool SupportsLinearFilter { get; set; }

        public bool Equals(GRVkYcbcrConversionInfo obj) =>
            Format == obj.Format && ExternalFormat == obj.ExternalFormat && YcbcrModel == obj.YcbcrModel
            && YcbcrRange == obj.YcbcrRange && XChromaOffset == obj.XChromaOffset && YChromaOffset == obj.YChromaOffset
            && ChromaFilter == obj.ChromaFilter && ForceExplicitReconstruction == obj.ForceExplicitReconstruction
            && Components == obj.Components && SamplerFilterMustMatchChromaFilter == obj.SamplerFilterMustMatchChromaFilter
            && SupportsLinearFilter == obj.SupportsLinearFilter;
        public override bool Equals(object? obj) => obj is GRVkYcbcrConversionInfo c && Equals(c);
        public override int GetHashCode() => HashCode.Combine(Format, ExternalFormat, YcbcrModel, YcbcrRange, XChromaOffset, YChromaOffset, ChromaFilter, Components);
        public static bool operator ==(GRVkYcbcrConversionInfo left, GRVkYcbcrConversionInfo right) => left.Equals(right);
        public static bool operator !=(GRVkYcbcrConversionInfo left, GRVkYcbcrConversionInfo right) => !left.Equals(right);
    }

#if FERRO_SKIA_V4
    public partial struct GrVkYcbcrConversionInfo
    {
        public uint Format { get; set; }
        public ulong ExternalFormat { get; set; }
        public uint YcbcrModel { get; set; }
        public uint YcbcrRange { get; set; }
        public uint XChromaOffset { get; set; }
        public uint YChromaOffset { get; set; }
        public uint ChromaFilter { get; set; }
        public uint ForceExplicitReconstruction { get; set; }
        public GRVkYcbcrComponents Components { get; set; }
        public uint FormatFeatures { get; set; }
        public bool SamplerFilterMustMatchChromaFilter { get; set; }
        public bool SupportsLinearFilter { get; set; }
    }
#else
    public partial struct GrVkYcbcrConversionInfo : IEquatable<GrVkYcbcrConversionInfo>
    {
        public uint Format { get; set; }
        public ulong ExternalFormat { get; set; }
        public uint YcbcrModel { get; set; }
        public uint YcbcrRange { get; set; }
        public uint XChromaOffset { get; set; }
        public uint YChromaOffset { get; set; }
        public uint ChromaFilter { get; set; }
        public uint ForceExplicitReconstruction { get; set; }
        public uint FormatFeatures { get; set; }

        public bool Equals(GrVkYcbcrConversionInfo obj) =>
            Format == obj.Format && ExternalFormat == obj.ExternalFormat && YcbcrModel == obj.YcbcrModel
            && YcbcrRange == obj.YcbcrRange && XChromaOffset == obj.XChromaOffset && YChromaOffset == obj.YChromaOffset
            && ChromaFilter == obj.ChromaFilter && ForceExplicitReconstruction == obj.ForceExplicitReconstruction
            && FormatFeatures == obj.FormatFeatures;
        public override bool Equals(object? obj) => obj is GrVkYcbcrConversionInfo c && Equals(c);
        public override int GetHashCode() => HashCode.Combine(Format, ExternalFormat, YcbcrModel, YcbcrRange, XChromaOffset, YChromaOffset, ChromaFilter, FormatFeatures);
        public static bool operator ==(GrVkYcbcrConversionInfo left, GrVkYcbcrConversionInfo right) => left.Equals(right);
        public static bool operator !=(GrVkYcbcrConversionInfo left, GrVkYcbcrConversionInfo right) => !left.Equals(right);
    }
#endif

    public partial struct GRVkImageInfo : IEquatable<GRVkImageInfo>
    {
        public ulong Image { get; set; }
        public GRVkAlloc Alloc { get; set; }
        public uint ImageTiling { get; set; }
        public uint ImageLayout { get; set; }
        public uint Format { get; set; }
        public uint ImageUsageFlags { get; set; }
        public uint SampleCount { get; set; }
        public uint LevelCount { get; set; }
        public uint CurrentQueueFamily { get; set; }
        public bool Protected { get; set; }
#if FERRO_SKIA_V4
        public GRVkYcbcrConversionInfo YcbcrConversionInfo { get; set; }
#else
        public GrVkYcbcrConversionInfo YcbcrConversionInfo { get; set; }
#endif
        public uint SharingMode { get; set; }

        public bool Equals(GRVkImageInfo obj) =>
            Image == obj.Image && Alloc == obj.Alloc && ImageTiling == obj.ImageTiling
            && ImageLayout == obj.ImageLayout && Format == obj.Format && ImageUsageFlags == obj.ImageUsageFlags
            && SampleCount == obj.SampleCount && LevelCount == obj.LevelCount
            && CurrentQueueFamily == obj.CurrentQueueFamily && Protected == obj.Protected
            && YcbcrConversionInfo == obj.YcbcrConversionInfo && SharingMode == obj.SharingMode;
        public override bool Equals(object? obj) => obj is GRVkImageInfo i && Equals(i);
        public override int GetHashCode() => HashCode.Combine(Image, Format, SampleCount, LevelCount, SharingMode);
        public static bool operator ==(GRVkImageInfo left, GRVkImageInfo right) => left.Equals(right);
        public static bool operator !=(GRVkImageInfo left, GRVkImageInfo right) => !left.Equals(right);
    }

    public unsafe partial class GRGlInterface
    {
        internal GRGlInterface(nint handle, bool owns) : base(handle, owns) { }

        public static GRGlInterface? Create()
        {
            if (!FerroSkiaNative.HasV3) return null;
            void* h = FerroSkiaNative.Api->GrGlInterfaceNewNative();
            return h != null ? new GRGlInterface((nint)h, true) : null;
        }

        [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
        private static void* LoadProcTrampoline(void* ctx, byte* name)
        {
            if (ctx == null || name == null) return null;
            var gch = GCHandle.FromIntPtr((nint)ctx);
            if (gch.Target is GRGlGetProcedureAddressDelegate del)
            {
                string? s = Marshal.PtrToStringUTF8((nint)name);
                if (!string.IsNullOrEmpty(s))
                    return (void*)del(s);
            }
            return null;
        }

        public static GRGlInterface? Create(GRGlGetProcedureAddressDelegate get)
        {
            if (get is null || !FerroSkiaNative.HasV3) return null;
            var gch = GCHandle.Alloc(get);
            try
            {
                void* h = FerroSkiaNative.Api->GrGlInterfaceNewLoadWith((void*)GCHandle.ToIntPtr(gch), &LoadProcTrampoline);
                return h != null ? new GRGlInterface((nint)h, true) : null;
            }
            finally
            {
                gch.Free();
            }
        }

        public static GRGlInterface? CreateOpenGl(GRGlGetProcedureAddressDelegate get) => Create(get);
        public static GRGlInterface? CreateGles(GRGlGetProcedureAddressDelegate get) => Create(get);
        public static GRGlInterface? CreateAngle(GRGlGetProcedureAddressDelegate get) => Create(get);
        public static GRGlInterface? CreateWebGl(GRGlGetProcedureAddressDelegate get) => Create(get);
        public static GRGlInterface? CreateAngle() => Create();

        public bool Validate() => _handle != IntPtr.Zero && FerroSkiaNative.HasV3 && FerroSkiaNative.Api->GrGlInterfaceValidate((void*)_handle) != 0;

        public bool HasExtension(string extension)
        {
            if (_handle == IntPtr.Zero || string.IsNullOrEmpty(extension) || !FerroSkiaNative.HasV3) return false;
            byte[] utf8 = Encoding.UTF8.GetBytes(extension);
            fixed (byte* bp = utf8)
                return FerroSkiaNative.Api->GrGlInterfaceHasExtension((void*)_handle, bp, utf8.Length) != 0;
        }

        protected override void DisposeNative()
        {
            if (_handle != IntPtr.Zero && FerroSkiaNative.HasV3)
                FerroSkiaNative.Api->GrGlInterfaceDestroy((void*)_handle);
        }
    }

    public unsafe partial class GRRecordingContext
    {
        protected GRBackend _backend;

        internal GRRecordingContext(nint handle, bool owns, GRBackend backend) : base(handle, owns)
        {
            _backend = backend;
        }

        public virtual GRBackend Backend => _backend;
        public virtual bool IsAbandoned => _handle == IntPtr.Zero || (FerroSkiaNative.HasV3 && FerroSkiaNative.Api->GrContextIsAbandoned((void*)_handle) != 0);
        public int MaxTextureSize => _handle != IntPtr.Zero ? 8192 : 0;
        public int MaxRenderTargetSize => _handle != IntPtr.Zero ? 8192 : 0;
        public virtual int GetMaxSurfaceSampleCount(SKColorType colorType) => _handle != IntPtr.Zero ? 4 : 0;
    }

    public unsafe partial class GRContext
    {
        internal GRContext(nint handle, bool owns, GRBackend backend) : base(handle, owns, backend) { }

        public override GRBackend Backend => _backend;
        public override bool IsAbandoned => _handle == IntPtr.Zero || (FerroSkiaNative.HasV3 && FerroSkiaNative.Api->GrContextIsAbandoned((void*)_handle) != 0);

        public static GRContext? CreateGl() => CreateGl((GRGlInterface?)null);
        public static GRContext? CreateGl(GRContextOptions options) => CreateGl(null, options);
        public static GRContext? CreateGl(GRGlInterface? backendContext, GRContextOptions options) => CreateGl(backendContext);
        public static GRContext? CreateGl(GRGlInterface? backendContext)
        {
            if (!FerroSkiaNative.HasV3) return null;
            void* h = FerroSkiaNative.Api->GrContextMakeGl(backendContext != null ? (void*)backendContext._handle : null);
            return h != null ? new GRContext((nint)h, true, GRBackend.OpenGL) : null;
        }

        public void Flush() => Flush(true, false);
        public void Flush(bool submit, bool synchronous = false)
        {
            if (_handle != IntPtr.Zero && FerroSkiaNative.HasV3)
                FerroSkiaNative.Api->GrContextFlushAndSubmit((void*)_handle, synchronous ? (byte)1 : (byte)0);
        }
        public void Submit(bool synchronous = false) => Flush(true, synchronous);

        public void Flush(SKImage image)
        {
            if (_handle != IntPtr.Zero && image != null && image._handle != IntPtr.Zero && FerroSkiaNative.HasV3)
                FerroSkiaNative.Api->GrContextFlushImage((void*)_handle, (void*)image._handle, 1);
        }

        public void Flush(SKSurface surface)
        {
            if (_handle != IntPtr.Zero && surface != null && surface._handle != IntPtr.Zero && FerroSkiaNative.HasV3)
            {
                surface.Flush();
                FerroSkiaNative.Api->GrContextFlushSurface((void*)_handle, (void*)surface._handle, 1, 0);
            }
        }

        public void CheckAsyncWorkCompletion()
        {
            if (_handle != IntPtr.Zero && FerroSkiaNative.HasV3)
                FerroSkiaNative.Api->GrContextCheckAsyncWork((void*)_handle);
        }

        public void ResetContext(uint state = 0xFFFFFFFFu)
        {
            if (_handle != IntPtr.Zero && FerroSkiaNative.HasV3)
                FerroSkiaNative.Api->GrContextReset((void*)_handle, state);
        }
        public void ResetContext(GRGlBackendState state) => ResetContext((uint)state);
        public void ResetContext(GRBackendState state) => ResetContext((uint)state);

        public void AbandonContext(bool releaseResources = false)
        {
            if (_handle != IntPtr.Zero && FerroSkiaNative.HasV3)
                FerroSkiaNative.Api->GrContextAbandon((void*)_handle);
        }

        public long GetResourceCacheLimit() => _handle != IntPtr.Zero && FerroSkiaNative.HasV3
            ? (long)FerroSkiaNative.Api->GrContextGetCacheLimit((void*)_handle)
            : 0;

        public void SetResourceCacheLimit(long maxResourceBytes)
        {
            if (_handle != IntPtr.Zero && FerroSkiaNative.HasV3)
                FerroSkiaNative.Api->GrContextSetCacheLimit((void*)_handle, (nuint)Math.Max(0, maxResourceBytes));
        }

        public void GetResourceCacheUsage(out int maxResources, out long maxResourceBytes)
        {
            maxResources = 0; maxResourceBytes = 0;
            if (_handle == IntPtr.Zero || !FerroSkiaNative.HasV3) return;
            int cnt = 0; nuint bytes = 0;
            FerroSkiaNative.Api->GrContextGetCacheUsage((void*)_handle, &cnt, &bytes);
            maxResources = cnt;
            maxResourceBytes = (long)bytes;
        }

        public void PurgeResources() => PurgeUnusedResources(0);
        public void PurgeUnusedResources(long milliseconds)
        {
            if (_handle != IntPtr.Zero && FerroSkiaNative.HasV3)
                FerroSkiaNative.Api->GrContextPurgeResources((void*)_handle, milliseconds);
        }
        public void PurgeUnlockedResources(bool scratchResourcesOnly) => PurgeResources();
        public void PurgeUnlockedResources(long bytesToPurge, bool preferScratchResources) => PurgeResources();

        protected override void DisposeNative()
        {
            if (_handle != IntPtr.Zero && FerroSkiaNative.HasV3)
                FerroSkiaNative.Api->GrContextDestroy((void*)_handle);
        }
    }

    public unsafe partial class GRBackendTexture
    {
        private readonly int _width, _height;
        private readonly bool _mipmapped;
        private readonly GRBackend _backend;
        private readonly GRGlTextureInfo _glInfo;

        public GRBackendTexture(int width, int height, bool mipmapped, GRGlTextureInfo glInfo) : base(IntPtr.Zero, owns: false)
        {
            _width = width; _height = height; _mipmapped = mipmapped; _backend = GRBackend.OpenGL; _glInfo = glInfo;
            if (FerroSkiaNative.HasV3)
            {
                void* h = FerroSkiaNative.Api->GrBackendTextureNewGl(width, height, mipmapped ? (byte)1 : (byte)0, glInfo.Target, glInfo.Id, glInfo.Format);
                if (h != null) AdoptOwnedNativeHandle((nint)h);
            }
        }

        public bool IsValid => _handle != IntPtr.Zero;
        public int Width => _width;
        public int Height => _height;
        public bool HasMipMaps => _mipmapped;
        public GRBackend Backend => _backend;
        public SKSizeI Size => new(_width, _height);
        public SKRectI Rect => SKRectI.Create(_width, _height);

        public GRGlTextureInfo GetGlTextureInfo() => _glInfo;
        public bool GetGlTextureInfo(out GRGlTextureInfo glInfo) { glInfo = _glInfo; return _backend == GRBackend.OpenGL; }

        protected override void DisposeNative()
        {
            if (_handle != IntPtr.Zero && FerroSkiaNative.HasV3)
                FerroSkiaNative.Api->GrBackendTextureDestroy((void*)_handle);
        }
    }

    public unsafe partial class GRBackendRenderTarget
    {
        private readonly int _width, _height, _sampleCount, _stencilBits;
        private readonly GRBackend _backend;
        private readonly GRGlFramebufferInfo _glInfo;

        public GRBackendRenderTarget(int width, int height, int sampleCount, int stencilBits, GRGlFramebufferInfo glInfo) : base(IntPtr.Zero, owns: false)
        {
            _width = width; _height = height; _sampleCount = sampleCount; _stencilBits = stencilBits;
            _backend = GRBackend.OpenGL; _glInfo = glInfo;
            if (FerroSkiaNative.HasV3)
            {
                void* h = FerroSkiaNative.Api->GrBackendRtNewGl(width, height, sampleCount, stencilBits, glInfo.FramebufferObjectId, glInfo.Format);
                if (h != null) AdoptOwnedNativeHandle((nint)h);
            }
        }

        public bool IsValid => _handle != IntPtr.Zero;
        public int Width => _width;
        public int Height => _height;
        public int SampleCount => _sampleCount;
        public int StencilBits => _stencilBits;
        public GRBackend Backend => _backend;
        public SKSizeI Size => new(_width, _height);
        public SKRectI Rect => SKRectI.Create(_width, _height);

        public GRGlFramebufferInfo GetGlFramebufferInfo() => _glInfo;
        public bool GetGlFramebufferInfo(out GRGlFramebufferInfo glInfo) { glInfo = _glInfo; return _backend == GRBackend.OpenGL; }

        protected override void DisposeNative()
        {
            if (_handle != IntPtr.Zero && FerroSkiaNative.HasV3)
                FerroSkiaNative.Api->GrBackendRtDestroy((void*)_handle);
        }
    }
}
