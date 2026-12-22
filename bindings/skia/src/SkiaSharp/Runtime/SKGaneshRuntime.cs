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

    /// <summary>What .NET says about a device and an image of Vulkan, as `VulkanDevice` and `VulkanImage` in `members.rs`.</summary>
    internal static unsafe class SKVulkan
    {
        internal struct Device
        {
            public nint Instance, PhysicalDevice, LogicalDevice, Queue;
            public delegate* unmanaged[Cdecl]<void*, byte*, nint, nint, nint> Resolve;
            public nint Context;
            public byte* InstanceExtensions; public nuint InstanceExtensionsSize;
            public byte* DeviceExtensions; public nuint DeviceExtensionsSize;
            public uint QueueIndex, MaxApiVersion, Protected;
        }

        internal struct Image
        {
            public ulong Handle, Memory, Offset, Size;
            public nint BackendMemory;
            public ulong ExternalFormat;
            public uint Flags, Tiling, Layout, Format, Usage, SampleCount, LevelCount, QueueFamily, Protected, SharingMode;
            public uint YcbcrFormat, YcbcrModel, YcbcrRange, XChromaOffset, YChromaOffset, ChromaFilter, ForceExplicitReconstruction;
            public GRVkYcbcrComponents Components;
            public uint MustMatchChromaFilter, SupportsLinearFilter;

            internal Image(in GRVkImageInfo info)
            {
                this = default;
#if !FERRO_SKIA_V4
                if (info.YcbcrConversionInfo.YcbcrModel != 0 || info.YcbcrConversionInfo.ExternalFormat != 0)
                    throw new NotSupportedException("GRVkImageInfo with a conversion from YCbCr is not supported by FerroUI.SkiaSharp yet.");
#endif
                Handle = info.Image; Memory = info.Alloc.Memory; Offset = info.Alloc.Offset; Size = info.Alloc.Size; BackendMemory = info.Alloc.BackendMemory;
                Flags = info.Alloc.Flags; Tiling = info.ImageTiling; Layout = info.ImageLayout; Format = info.Format; Usage = info.ImageUsageFlags;
                SampleCount = info.SampleCount; LevelCount = info.LevelCount; QueueFamily = info.CurrentQueueFamily;
                Protected = info.Protected ? 1u : 0; SharingMode = info.SharingMode;
                GRVkYcbcrConversionInfo color = info.YcbcrConversionInfo;
                ExternalFormat = color.ExternalFormat; YcbcrFormat = color.Format; YcbcrModel = color.YcbcrModel; YcbcrRange = color.YcbcrRange;
                XChromaOffset = color.XChromaOffset; YChromaOffset = color.YChromaOffset; ChromaFilter = color.ChromaFilter;
                ForceExplicitReconstruction = color.ForceExplicitReconstruction; Components = color.Components;
                MustMatchChromaFilter = color.SamplerFilterMustMatchChromaFilter ? 1u : 0; SupportsLinearFilter = color.SupportsLinearFilter ? 1u : 0;
            }
        }

        [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
        private static nint Resolve(void* context, byte* name, nint instance, nint device)
            => GCHandle.FromIntPtr((nint)context).Target is Func<string, nint, nint, nint> get ? get(Marshal.PtrToStringUTF8((nint)name) ?? "", instance, device) : 0;

        /// <summary>Calls the library with a device, which Skia asks for its functions until the call returns.</summary>
        internal static void* With(Device device, Func<string, nint, nint, nint>? get, string[]? instanceExtensions, string[]? deviceExtensions, Func<nint, nint> make)
        {
            if (get is null) return null;
            byte[] ofInstance = Encoding.UTF8.GetBytes(string.Join('\0', instanceExtensions ?? Array.Empty<string>()));
            byte[] ofDevice = Encoding.UTF8.GetBytes(string.Join('\0', deviceExtensions ?? Array.Empty<string>()));
            var context = GCHandle.Alloc(get);
            try
            {
                fixed (byte* first = ofInstance, second = ofDevice)
                {
                    device.Resolve = &Resolve;
                    device.Context = GCHandle.ToIntPtr(context);
                    device.InstanceExtensions = first; device.InstanceExtensionsSize = (nuint)ofInstance.Length;
                    device.DeviceExtensions = second; device.DeviceExtensionsSize = (nuint)ofDevice.Length;
                    return (void*)make((nint)(&device));
                }
            }
            finally
            {
                context.Free();
            }
        }

        /// <summary>Only a library that was built with it draws with Vulkan.</summary>
        internal static void Check()
        {
            if (FerroSkiaMembers.GrContextHasVulkan() == 0)
                throw new NotSupportedException("Skia is built without Vulkan for this platform.");
        }
    }

    public unsafe partial class GRVkExtensions
    {
        internal string[]? _instance, _device;

        public GRVkExtensions() { }

        public static GRVkExtensions Create(GRVkGetProcedureAddressDelegate getProc, nint vkInstance, nint vkPhysicalDevice, string[]? instanceExtensions, string[]? deviceExtensions)
        {
            var extensions = new GRVkExtensions();
            extensions.Initialize(getProc, vkInstance, vkPhysicalDevice, instanceExtensions, deviceExtensions);
            return extensions;
        }

        public void Initialize(GRVkGetProcedureAddressDelegate getProc, nint vkInstance, nint vkPhysicalDevice) => Initialize(getProc, vkInstance, vkPhysicalDevice, null, null);

        // The names are what Skia needs: it asks the device of the context for the versions when the context is made.
        public void Initialize(GRVkGetProcedureAddressDelegate getProc, nint vkInstance, nint vkPhysicalDevice, string[]? instanceExtensions, string[]? deviceExtensions)
        {
            if (getProc is null) throw new ArgumentNullException(nameof(getProc));
            _instance = instanceExtensions;
            _device = deviceExtensions;
        }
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
    }

    public unsafe partial class GRContext
    {
        internal GRContext(nint handle, bool owns, GRBackend backend) : base(handle, owns, backend) { }

        public override GRBackend Backend => _backend;
        public override bool IsAbandoned => _handle == IntPtr.Zero || (FerroSkiaNative.HasV3 && FerroSkiaNative.Api->GrContextIsAbandoned((void*)_handle) != 0);

        public static GRContext? CreateGl() => CreateGl((GRGlInterface?)null);
        public static GRContext? CreateGl(GRContextOptions options) => CreateGl(null, options);
        public static GRContext? CreateGl(GRGlInterface? backendContext, GRContextOptions? options)
        {
            if (options == null) return CreateGl(backendContext);
            void* h = FerroSkiaMembers.GrContextCreateGl(backendContext != null ? (void*)backendContext._handle : null,
                options.AvoidStencilBuffers ? (byte)1 : (byte)0, options.RuntimeProgramCacheSize, (nuint)Math.Max(0, options.GlyphCacheTextureMaximumBytes),
                options.AllowPathMaskCaching ? (byte)1 : (byte)0, options.DoManualMipmapping ? (byte)1 : (byte)0, options.BufferMapThreshold);
            GC.KeepAlive(backendContext);
            return h != null ? new GRContext((nint)h, true, GRBackend.OpenGL) : null;
        }
        public static GRContext? CreateGl(GRGlInterface? backendContext)
        {
            if (!FerroSkiaNative.HasV3) return null;
            void* h = FerroSkiaNative.Api->GrContextMakeGl(backendContext != null ? (void*)backendContext._handle : null);
            return h != null ? new GRContext((nint)h, true, GRBackend.OpenGL) : null;
        }

        public static GRContext? CreateVulkan(GRVkBackendContext backendContext) => CreateVulkan(backendContext, null);
        public static GRContext? CreateVulkan(GRVkBackendContext backendContext, GRContextOptions? options)
        {
            if (backendContext is null) throw new ArgumentNullException(nameof(backendContext));
            SKVulkan.Check();
            options ??= new GRContextOptions();
            var get = backendContext.GetProcedureAddress;
            void* h = SKVulkan.With(new SKVulkan.Device
            {
                Instance = backendContext.VkInstance, PhysicalDevice = backendContext.VkPhysicalDevice,
                LogicalDevice = backendContext.VkDevice, Queue = backendContext.VkQueue, QueueIndex = backendContext.GraphicsQueueIndex,
                MaxApiVersion = backendContext.MaxAPIVersion, Protected = backendContext.ProtectedContext ? 1u : 0,
            }, get is null ? null : new Func<string, nint, nint, nint>(get), backendContext.Extensions?._instance, backendContext.Extensions?._device,
                device => (nint)FerroSkiaMembers.GrContextCreateVulkan((void*)device, options.AvoidStencilBuffers ? (byte)1 : (byte)0, options.RuntimeProgramCacheSize,
                    (nuint)Math.Max(0, options.GlyphCacheTextureMaximumBytes), options.AllowPathMaskCaching ? (byte)1 : (byte)0, options.DoManualMipmapping ? (byte)1 : (byte)0, options.BufferMapThreshold));
            return h != null ? new GRContext((nint)h, true, GRBackend.Vulkan) : null;
        }

        public void Flush(SKImage image)
        {
            if (_handle != IntPtr.Zero && image != null && image._handle != IntPtr.Zero && FerroSkiaNative.HasV3)
                FerroSkiaNative.Api->GrContextFlushImage((void*)_handle, (void*)image._handle, 1);
        }

        public void Flush(SKSurface surface)
        {
            if (_handle != IntPtr.Zero && surface != null && surface._handle != IntPtr.Zero && FerroSkiaNative.HasV3)
            {
                FerroSkiaRing.Current.Flush();
                FerroSkiaNative.Api->GrContextFlushSurface((void*)_handle, (void*)surface._handle, 1, 0);
            }
        }

        public void CheckAsyncWorkCompletion()
        {
            if (_handle != IntPtr.Zero && FerroSkiaNative.HasV3)
                FerroSkiaNative.Api->GrContextCheckAsyncWork((void*)_handle);
        }

        public void ResetContext(uint state)
        {
            if (_handle != IntPtr.Zero && FerroSkiaNative.HasV3)
                FerroSkiaNative.Api->GrContextReset((void*)_handle, state);
        }
        public void ResetContext(GRGlBackendState state) => ResetContext((uint)state);
        public void ResetContext(GRBackendState state = GRBackendState.All) => ResetContext((uint)state);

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

        public void PurgeUnusedResources(long milliseconds)
        {
            if (_handle != IntPtr.Zero && FerroSkiaNative.HasV3)
                FerroSkiaNative.Api->GrContextPurgeResources((void*)_handle, milliseconds);
        }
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

        public GRBackendTexture(int width, int height, GRVkImageInfo vkInfo) : base(IntPtr.Zero, owns: false)
        {
            SKVulkan.Check();
            _width = width; _height = height; _mipmapped = vkInfo.LevelCount > 1; _backend = GRBackend.Vulkan;
            var image = new SKVulkan.Image(in vkInfo);
            void* h = FerroSkiaMembers.GrBackendTextureCreateVulkan(width, height, &image);
            if (h != null) AdoptOwnedNativeHandle((nint)h);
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

        public GRBackendRenderTarget(int width, int height, int sampleCount, GRVkImageInfo vkImageInfo) : this(width, height, vkImageInfo) { }
        public GRBackendRenderTarget(int width, int height, GRVkImageInfo vkImageInfo) : base(IntPtr.Zero, owns: false)
        {
            SKVulkan.Check();
            _width = width; _height = height; _sampleCount = (int)Math.Max(1, vkImageInfo.SampleCount); _backend = GRBackend.Vulkan;
            var image = new SKVulkan.Image(in vkImageInfo);
            void* h = FerroSkiaMembers.GrBackendRenderTargetCreateVulkan(width, height, &image);
            if (h != null) AdoptOwnedNativeHandle((nint)h);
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
