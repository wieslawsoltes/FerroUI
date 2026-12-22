#nullable enable
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using FerroUI.SkiaSharp.Interop;

namespace SkiaSharp
{
    internal static class SKGraphiteBackendMap
    {
        // Native C ABI backend IDs: 0 = Metal, 1 = Vulkan, 2 = Dawn.
        // Managed SkiaSharp v4 `SKGraphiteBackend` enum: Dawn = 0, Metal = 1, Vulkan = 2, Unknown = -1.
        public static int ToNative(SKGraphiteBackend backend) => backend switch
        {
            SKGraphiteBackend.Metal => 0,
            SKGraphiteBackend.Vulkan => 1,
            SKGraphiteBackend.Dawn => 2,
            _ => -1,
        };

        public static SKGraphiteBackend FromNative(int native) => native switch
        {
            0 => SKGraphiteBackend.Metal,
            1 => SKGraphiteBackend.Vulkan,
            2 => SKGraphiteBackend.Dawn,
            _ => SKGraphiteBackend.Unknown,
        };
    }

    public partial struct SKGraphiteDawnTextureInfo : IEquatable<SKGraphiteDawnTextureInfo>
    {
        public byte SampleCount { get; set; }
        public bool Mipmapped { get; set; }
        public uint Format { get; set; }
        public uint ViewFormat { get; set; }
        public uint Aspect { get; set; }
        public ulong Usage { get; set; }
        public uint Slice { get; set; }

        internal FerroSkiaGraphiteDawnTextureInfoNative ToNative() => new()
        {
            SampleCount = SampleCount == 0 ? (byte)1 : SampleCount,
            Mipmapped = Mipmapped ? (byte)1 : (byte)0,
            Format = Format,
            ViewFormat = ViewFormat,
            Aspect = Aspect == 0 ? 1u : Aspect,
            Usage = Usage,
            Slice = Slice,
        };

        public bool Equals(SKGraphiteDawnTextureInfo obj) =>
            SampleCount == obj.SampleCount && Mipmapped == obj.Mipmapped && Format == obj.Format
            && ViewFormat == obj.ViewFormat && Aspect == obj.Aspect && Usage == obj.Usage
            && Slice == obj.Slice;
        public override bool Equals(object? obj) => obj is SKGraphiteDawnTextureInfo o && Equals(o);
        public override int GetHashCode() => HashCode.Combine(SampleCount, Mipmapped, Format, ViewFormat, Aspect, Usage, Slice);
        public static bool operator ==(SKGraphiteDawnTextureInfo left, SKGraphiteDawnTextureInfo right) => left.Equals(right);
        public static bool operator !=(SKGraphiteDawnTextureInfo left, SKGraphiteDawnTextureInfo right) => !left.Equals(right);
    }

    public partial struct SKGraphiteContextOptions : IEquatable<SKGraphiteContextOptions>
    {
        public bool DisableDriverCorrectnessWorkarounds { get; set; }
        public int InternalMultisampleCount { get; set; }
        public long GpuBudgetInBytes { get; set; }
        public bool RequireOrderedRecordings { get; set; }
        public bool SetBackendLabels { get; set; }

        internal FerroSkiaGraphiteContextOptionsNative ToNative() => new()
        {
            DisableDriverCorrectnessWorkarounds = DisableDriverCorrectnessWorkarounds ? (byte)1 : (byte)0,
            RequireOrderedRecordings = RequireOrderedRecordings ? (byte)1 : (byte)0,
            SetBackendLabels = SetBackendLabels ? (byte)1 : (byte)0,
            InternalMultisampleCount = InternalMultisampleCount,
            GpuBudgetInBytes = GpuBudgetInBytes,
        };

        public bool Equals(SKGraphiteContextOptions obj) =>
            DisableDriverCorrectnessWorkarounds == obj.DisableDriverCorrectnessWorkarounds
            && InternalMultisampleCount == obj.InternalMultisampleCount
            && GpuBudgetInBytes == obj.GpuBudgetInBytes
            && RequireOrderedRecordings == obj.RequireOrderedRecordings
            && SetBackendLabels == obj.SetBackendLabels;
        public override bool Equals(object? obj) => obj is SKGraphiteContextOptions o && Equals(o);
        public override int GetHashCode() => HashCode.Combine(DisableDriverCorrectnessWorkarounds, InternalMultisampleCount, GpuBudgetInBytes, RequireOrderedRecordings, SetBackendLabels);
        public static bool operator ==(SKGraphiteContextOptions left, SKGraphiteContextOptions right) => left.Equals(right);
        public static bool operator !=(SKGraphiteContextOptions left, SKGraphiteContextOptions right) => !left.Equals(right);
    }

    public unsafe partial struct SKGraphiteDawnBackendContextInit : IEquatable<SKGraphiteDawnBackendContextInit>
    {
        public void* Instance { get; set; }
        public void* Device { get; set; }
        public void* Queue { get; set; }
        public bool NonYielding { get; set; }

        public bool Equals(SKGraphiteDawnBackendContextInit obj) =>
            Instance == obj.Instance && Device == obj.Device && Queue == obj.Queue && NonYielding == obj.NonYielding;
        public override bool Equals(object? obj) => obj is SKGraphiteDawnBackendContextInit o && Equals(o);
        public override int GetHashCode() => HashCode.Combine((nint)Instance, (nint)Device, (nint)Queue, NonYielding);
        public static bool operator ==(SKGraphiteDawnBackendContextInit left, SKGraphiteDawnBackendContextInit right) => left.Equals(right);
        public static bool operator !=(SKGraphiteDawnBackendContextInit left, SKGraphiteDawnBackendContextInit right) => !left.Equals(right);
    }

    public unsafe partial struct SKGraphiteMtlBackendContextInit : IEquatable<SKGraphiteMtlBackendContextInit>
    {
        public void* Device { get; set; }
        public void* Queue { get; set; }

        public bool Equals(SKGraphiteMtlBackendContextInit obj) => Device == obj.Device && Queue == obj.Queue;
        public override bool Equals(object? obj) => obj is SKGraphiteMtlBackendContextInit o && Equals(o);
        public override int GetHashCode() => HashCode.Combine((nint)Device, (nint)Queue);
        public static bool operator ==(SKGraphiteMtlBackendContextInit left, SKGraphiteMtlBackendContextInit right) => left.Equals(right);
        public static bool operator !=(SKGraphiteMtlBackendContextInit left, SKGraphiteMtlBackendContextInit right) => !left.Equals(right);
    }

    public partial struct SKGraphiteVkTextureInfo : IEquatable<SKGraphiteVkTextureInfo>
    {
        public int SampleCount { get; set; }
        public bool Mipmapped { get; set; }
        public uint Flags { get; set; }
        public int Format { get; set; }
        public int ImageTiling { get; set; }
        public uint ImageUsageFlags { get; set; }
        public int SharingMode { get; set; }
        public uint AspectMask { get; set; }

        internal FerroSkiaGraphiteVkTextureInfoNative ToNative() => new()
        {
            SampleCount = SampleCount,
            Mipmapped = Mipmapped ? (byte)1 : (byte)0,
            Flags = Flags,
            Format = Format,
            ImageTiling = ImageTiling,
            ImageUsageFlags = ImageUsageFlags,
            SharingMode = SharingMode,
            AspectMask = AspectMask,
        };

        public bool Equals(SKGraphiteVkTextureInfo obj) =>
            SampleCount == obj.SampleCount && Mipmapped == obj.Mipmapped && Flags == obj.Flags
            && Format == obj.Format && ImageTiling == obj.ImageTiling && ImageUsageFlags == obj.ImageUsageFlags
            && SharingMode == obj.SharingMode && AspectMask == obj.AspectMask;
        public override bool Equals(object? obj) => obj is SKGraphiteVkTextureInfo o && Equals(o);
        public override int GetHashCode() => HashCode.Combine(SampleCount, Mipmapped, Flags, Format, ImageTiling, ImageUsageFlags, SharingMode, AspectMask);
        public static bool operator ==(SKGraphiteVkTextureInfo left, SKGraphiteVkTextureInfo right) => left.Equals(right);
        public static bool operator !=(SKGraphiteVkTextureInfo left, SKGraphiteVkTextureInfo right) => !left.Equals(right);
    }

    public partial struct SKGraphiteInsertRecordingInfo : IEquatable<SKGraphiteInsertRecordingInfo>
    {
        public nint Recording { get; set; }
        public nint TargetSurface { get; set; }
        public int TargetTranslationX { get; set; }
        public int TargetTranslationY { get; set; }
        public SKRectI TargetClip { get; set; }

        internal unsafe FerroSkiaGraphiteInsertInfoNative ToNative() => new()
        {
            Recording = (void*)Recording,
            TargetSurface = (void*)TargetSurface,
            TargetTranslationX = TargetTranslationX,
            TargetTranslationY = TargetTranslationY,
            TargetClip = new FerroSkiaIRectNative { Left = TargetClip.Left, Top = TargetClip.Top, Right = TargetClip.Right, Bottom = TargetClip.Bottom },
        };

        public bool Equals(SKGraphiteInsertRecordingInfo obj) =>
            Recording == obj.Recording && TargetSurface == obj.TargetSurface
            && TargetTranslationX == obj.TargetTranslationX && TargetTranslationY == obj.TargetTranslationY
            && TargetClip == obj.TargetClip;
        public override bool Equals(object? obj) => obj is SKGraphiteInsertRecordingInfo o && Equals(o);
        public override int GetHashCode() => HashCode.Combine(Recording, TargetSurface, TargetTranslationX, TargetTranslationY, TargetClip);
        public static bool operator ==(SKGraphiteInsertRecordingInfo left, SKGraphiteInsertRecordingInfo right) => left.Equals(right);
        public static bool operator !=(SKGraphiteInsertRecordingInfo left, SKGraphiteInsertRecordingInfo right) => !left.Equals(right);
    }

    public partial struct SKGraphiteSubmitInfo : IEquatable<SKGraphiteSubmitInfo>
    {
        public bool Sync { get; set; }
        public bool MarkBoundary { get; set; }
        public ulong FrameID { get; set; }

        internal FerroSkiaGraphiteSubmitInfoNative ToNative() => new()
        {
            Sync = Sync ? (byte)1 : (byte)0,
            MarkBoundary = MarkBoundary ? (byte)1 : (byte)0,
            FrameId = FrameID,
        };

        public bool Equals(SKGraphiteSubmitInfo obj) => Sync == obj.Sync && MarkBoundary == obj.MarkBoundary && FrameID == obj.FrameID;
        public override bool Equals(object? obj) => obj is SKGraphiteSubmitInfo o && Equals(o);
        public override int GetHashCode() => HashCode.Combine(Sync, MarkBoundary, FrameID);
        public static bool operator ==(SKGraphiteSubmitInfo left, SKGraphiteSubmitInfo right) => left.Equals(right);
        public static bool operator !=(SKGraphiteSubmitInfo left, SKGraphiteSubmitInfo right) => !left.Equals(right);
    }

    public partial class SKGraphiteDawnBackendContext : IDisposable
    {
        public SKGraphiteDawnBackendContext() { }
        public nint WgpuInstance { get; set; }
        public nint WgpuDevice { get; set; }
        public nint WgpuQueue { get; set; }
        public bool NonYielding { get; set; }

        protected virtual void Dispose(bool disposing)
        {
            WgpuInstance = IntPtr.Zero;
            WgpuDevice = IntPtr.Zero;
            WgpuQueue = IntPtr.Zero;
            NonYielding = false;
        }
        public void Dispose() { Dispose(true); GC.SuppressFinalize(this); }
    }

    public partial class SKGraphiteMtlBackendContext : IDisposable
    {
        public SKGraphiteMtlBackendContext() { }
        public nint MtlDevice { get; set; }
        public nint MtlQueue { get; set; }

        protected virtual void Dispose(bool disposing)
        {
            MtlDevice = IntPtr.Zero;
            MtlQueue = IntPtr.Zero;
        }
        public void Dispose() { Dispose(true); GC.SuppressFinalize(this); }
    }

    public partial class SKGraphiteVkBackendContext : IDisposable
    {
        public SKGraphiteVkBackendContext() { }
        public nint VkInstance { get; set; }
        public nint VkPhysicalDevice { get; set; }
        public nint VkDevice { get; set; }
        public nint VkQueue { get; set; }
        public uint GraphicsQueueIndex { get; set; }
        public uint MaxApiVersion { get; set; }
        public bool ProtectedContext { get; set; }
        public SKGraphiteVkGetProcedureAddressDelegate? GetProcedureAddress { get; set; }

        public void Dispose()
        {
            VkInstance = IntPtr.Zero;
            VkPhysicalDevice = IntPtr.Zero;
            VkDevice = IntPtr.Zero;
            VkQueue = IntPtr.Zero;
            GetProcedureAddress = null;
            GC.SuppressFinalize(this);
        }

        ~SKGraphiteVkBackendContext() { }
    }

    public unsafe partial class SKGraphiteTextureInfo
    {
        private readonly SKGraphiteBackend _backend;
        private readonly int _sampleCount;
        private readonly bool _mipmapped;

        internal SKGraphiteTextureInfo(nint handle, bool owns, SKGraphiteBackend backend, int sampleCount = 1, bool mipmapped = false)
            : base(handle, owns)
        {
            _backend = backend;
            _sampleCount = sampleCount;
            _mipmapped = mipmapped;
        }

        public bool IsValid => _handle != IntPtr.Zero && FerroSkiaNative.HasV3 && FerroSkiaNative.Api->GraphiteTextureInfoIsValid((void*)_handle) != 0;

        public SKGraphiteBackend Backend => _handle != IntPtr.Zero && FerroSkiaNative.HasV3
            ? SKGraphiteBackendMap.FromNative(FerroSkiaNative.Api->GraphiteTextureInfoBackend((void*)_handle))
            : _backend;

        public int SampleCount => _sampleCount;
        public bool Mipmapped => _mipmapped;

        public static SKGraphiteTextureInfo? CreateVulkan(SKGraphiteVkTextureInfo info)
        {
            if (!FerroSkiaNative.HasV3) return null;
            if (FerroSkiaNative.Api->GraphiteIsBackendAvailable(SKGraphiteBackendMap.ToNative(SKGraphiteBackend.Vulkan)) == 0) return null;
            return new SKGraphiteTextureInfo(IntPtr.Zero, false, SKGraphiteBackend.Vulkan, info.SampleCount, info.Mipmapped);
        }

        protected override void DisposeNative()
        {
            if (_handle != IntPtr.Zero && FerroSkiaNative.HasV3)
                FerroSkiaNative.Api->GraphiteTextureInfoDestroy((void*)_handle);
        }
    }

    public unsafe partial class SKGraphiteBackendTexture
    {
        private readonly SKGraphiteBackend _backend;
        private readonly SKSizeI _dims;

        internal SKGraphiteBackendTexture(nint handle, bool owns, SKGraphiteBackend backend, int width, int height)
            : base(handle, owns)
        {
            _backend = backend;
            _dims = new SKSizeI(width, height);
        }

        public bool IsValid => _handle != IntPtr.Zero && FerroSkiaNative.HasV3 && FerroSkiaNative.Api->GraphiteBackendTextureIsValid((void*)_handle) != 0;
        public SKGraphiteBackend Backend => _backend;

        public SKSizeI Dimensions
        {
            get
            {
                if (_handle != IntPtr.Zero && FerroSkiaNative.HasV3)
                {
                    int w = 0, h = 0;
                    FerroSkiaNative.Api->GraphiteBackendTextureDimensions((void*)_handle, &w, &h);
                    if (w > 0 || h > 0) return new SKSizeI(w, h);
                }
                return _dims;
            }
        }

        public static SKGraphiteBackendTexture? CreateMetal(int width, int height, nint mtlTexture)
        {
            if (mtlTexture == IntPtr.Zero || width <= 0 || height <= 0 || !FerroSkiaNative.HasV3) return null;
            void* h = FerroSkiaNative.Api->GraphiteBackendTextureMakeMetal(width, height, (void*)mtlTexture);
            return h != null ? new SKGraphiteBackendTexture((nint)h, true, SKGraphiteBackend.Metal, width, height) : null;
        }

        public static SKGraphiteBackendTexture? CreateVulkan(int width, int height, SKGraphiteVkTextureInfo info, int imageLayout, uint queueFamilyIndex, nint vkImage)
        {
            if (vkImage == IntPtr.Zero || width <= 0 || height <= 0 || !FerroSkiaNative.HasV3) return null;
            if (info.Mipmapped || info.SampleCount > 1 || info.Flags != 0 || info.SharingMode != 0)
                throw new NotSupportedException("SKGraphiteBackendTexture.CreateVulkan with levels, samples, flags or a shared image is not supported by FerroUI.SkiaSharp yet.");
            var ni = info.ToNative();
            void* h = FerroSkiaNative.Api->GraphiteBackendTextureMakeVulkan(width, height, &ni, (uint)imageLayout, queueFamilyIndex, (ulong)vkImage);
            return h != null ? new SKGraphiteBackendTexture((nint)h, true, SKGraphiteBackend.Vulkan, width, height) : null;
        }

        public static SKGraphiteBackendTexture? CreateDawn(nint wgpuTexture)
        {
            if (wgpuTexture == IntPtr.Zero || !FerroSkiaNative.HasGraphiteDawn) return null;
            void* h = FerroSkiaNative.Api->GraphiteBackendTextureMakeDawn((void*)wgpuTexture);
            if (h == null) return null;
            int w = 0, hgt = 0;
            FerroSkiaNative.Api->GraphiteBackendTextureDimensions(h, &w, &hgt);
            return new SKGraphiteBackendTexture((nint)h, true, SKGraphiteBackend.Dawn, w, hgt);
        }

        public static SKGraphiteBackendTexture? CreateDawn(int width, int height, SKGraphiteDawnTextureInfo info, nint wgpuTexture)
        {
            if (wgpuTexture == IntPtr.Zero || width <= 0 || height <= 0 || !FerroSkiaNative.HasGraphiteDawn) return null;
            var ni = info.ToNative();
            void* h = FerroSkiaNative.Api->GraphiteBackendTextureMakeDawnWithInfo(width, height, &ni, (void*)wgpuTexture);
            return h != null ? new SKGraphiteBackendTexture((nint)h, true, SKGraphiteBackend.Dawn, width, height) : null;
        }

        public static SKGraphiteBackendTexture? CreateDawnView(int width, int height, SKGraphiteDawnTextureInfo info, nint wgpuTextureView)
        {
            if (wgpuTextureView == IntPtr.Zero || width <= 0 || height <= 0 || !FerroSkiaNative.HasGraphiteDawn) return null;
            var ni = info.ToNative();
            void* h = FerroSkiaNative.Api->GraphiteBackendTextureMakeDawnView(width, height, &ni, (void*)wgpuTextureView);
            return h != null ? new SKGraphiteBackendTexture((nint)h, true, SKGraphiteBackend.Dawn, width, height) : null;
        }

        protected override void DisposeNative()
        {
            if (_handle != IntPtr.Zero && FerroSkiaNative.HasV3)
                FerroSkiaNative.Api->GraphiteBackendTextureDestroy((void*)_handle);
        }
    }

    public unsafe partial class SKGraphiteRecording
    {
        internal SKGraphiteRecording(nint handle, bool owns) : base(handle, owns) { }

        protected override void DisposeNative()
        {
            if (_handle != IntPtr.Zero && FerroSkiaNative.HasV3)
                FerroSkiaNative.Api->GraphiteRecordingDestroy((void*)_handle);
        }
    }

    public unsafe partial class SKGraphiteRecorder
    {
        private readonly SKGraphiteBackend _backend;
        private readonly Action? _onDispose;

        internal SKGraphiteRecorder(nint handle, bool owns, SKGraphiteBackend backend, Action? onDispose = null)
            : base(handle, owns)
        {
            _backend = backend;
            _onDispose = onDispose;
        }

        public SKGraphiteBackend Backend => _handle != IntPtr.Zero && FerroSkiaNative.HasV3
            ? SKGraphiteBackendMap.FromNative(FerroSkiaNative.Api->GraphiteRecorderBackend((void*)_handle))
            : _backend;

        public SKGraphiteRecording? Snap()
        {
            if (_handle == IntPtr.Zero || !FerroSkiaNative.HasV3) return null;
            void* rec = FerroSkiaNative.Api->GraphiteRecorderSnap((void*)_handle);
            return rec != null ? new SKGraphiteRecording((nint)rec, true) : null;
        }

        public SKGraphiteBackendTexture? CreateBackendTexture(int width, int height, SKGraphiteTextureInfo info)
            => throw new NotSupportedException("SKGraphiteRecorder.CreateBackendTexture is not supported by FerroUI.SkiaSharp yet.");

        protected override void DisposeManaged()
        {
            _onDispose?.Invoke();
        }

        protected override void DisposeNative()
        {
            if (_handle != IntPtr.Zero && FerroSkiaNative.HasV3)
                FerroSkiaNative.Api->GraphiteRecorderDestroy((void*)_handle);
        }
    }

    public unsafe partial class SKGraphiteContext
    {
        private readonly SKGraphiteBackend _backend;

        internal SKGraphiteContext(nint handle, bool owns, SKGraphiteBackend backend) : base(handle, owns) => _backend = backend;

        public SKGraphiteBackend Backend => _backend;

        public bool IsDeviceLost => _handle == IntPtr.Zero || (FerroSkiaNative.HasV3 && FerroSkiaNative.Api->GraphiteContextIsDeviceLost((void*)_handle) != 0);

        public bool HasUnfinishedGpuWork => _handle != IntPtr.Zero && FerroSkiaNative.HasGraphiteDawn
            && FerroSkiaNative.Api->GraphiteContextHasUnfinishedGpuWork((void*)_handle) != 0;

        public long MaxBudgetedBytes
        {
            get => FerroSkiaMembers.GraphiteContextMaxBudgetedBytes((void*)_handle);
            set => FerroSkiaMembers.GraphiteContextSetMaxBudgetedBytes((void*)_handle, value);
        }

        public static bool IsBackendAvailable(SKGraphiteBackend backend)
            => FerroSkiaNative.IsAvailable && FerroSkiaNative.HasV3
                && FerroSkiaNative.Api->GraphiteIsBackendAvailable(SKGraphiteBackendMap.ToNative(backend)) != 0;

        public static SKGraphiteContext? CreateMetal(SKGraphiteMtlBackendContext backendContext)
            => CreateMetal(backendContext, default);

        public static SKGraphiteContext? CreateMetal(SKGraphiteMtlBackendContext backendContext, SKGraphiteContextOptions options)
        {
            if (backendContext is null || backendContext.MtlDevice == IntPtr.Zero || backendContext.MtlQueue == IntPtr.Zero || !FerroSkiaNative.HasV3)
                return null;
            var opt = options.ToNative();
            void* h = FerroSkiaNative.Api->GraphiteContextMakeMetal((void*)backendContext.MtlDevice, (void*)backendContext.MtlQueue, &opt);
            return h != null ? new SKGraphiteContext((nint)h, true, SKGraphiteBackend.Metal) : null;
        }

        public static SKGraphiteContext? CreateVulkan(SKGraphiteVkBackendContext backendContext)
            => CreateVulkan(backendContext, default);

        public static SKGraphiteContext? CreateVulkan(SKGraphiteVkBackendContext backendContext, SKGraphiteContextOptions options)
        {
            if (backendContext is null || backendContext.VkDevice == IntPtr.Zero || !IsBackendAvailable(SKGraphiteBackend.Vulkan))
                return null;
            var get = backendContext.GetProcedureAddress;
            void* h = SKVulkan.With(new SKVulkan.Device
            {
                Instance = backendContext.VkInstance, PhysicalDevice = backendContext.VkPhysicalDevice,
                LogicalDevice = backendContext.VkDevice, Queue = backendContext.VkQueue, QueueIndex = backendContext.GraphicsQueueIndex,
                MaxApiVersion = backendContext.MaxApiVersion, Protected = backendContext.ProtectedContext ? 1u : 0,
            }, get is null ? null : new Func<string, nint, nint, nint>(get), null, null, device =>
            {
                var native = options.ToNative();
                return (nint)FerroSkiaMembers.GraphiteContextCreateVulkan((void*)device, &native);
            });
            return h != null ? new SKGraphiteContext((nint)h, true, SKGraphiteBackend.Vulkan) : null;
        }

        public static SKGraphiteContext? CreateDawn(SKGraphiteDawnBackendContext backendContext)
            => CreateDawn(backendContext, default);

        public static SKGraphiteContext? CreateDawn(SKGraphiteDawnBackendContext backendContext, SKGraphiteContextOptions options)
        {
            if (backendContext is null
                || backendContext.WgpuInstance == IntPtr.Zero
                || backendContext.WgpuDevice == IntPtr.Zero
                || backendContext.WgpuQueue == IntPtr.Zero
                || !FerroSkiaNative.HasGraphiteDawn)
                return null;
            var bc = new FerroSkiaGraphiteDawnBackendContextNative
            {
                Instance = (void*)backendContext.WgpuInstance,
                Device = (void*)backendContext.WgpuDevice,
                Queue = (void*)backendContext.WgpuQueue,
                NonYielding = backendContext.NonYielding ? (byte)1 : (byte)0,
            };
            var opt = options.ToNative();
            void* h = FerroSkiaNative.Api->GraphiteContextMakeDawn(&bc, &opt);
            return h != null ? new SKGraphiteContext((nint)h, true, SKGraphiteBackend.Dawn) : null;
        }

        public static SKGraphiteContext? CreateDawn(SKGraphiteDawnBackendContextInit backendContext, SKGraphiteContextOptions options = default)
        {
            if (backendContext.Instance == null
                || backendContext.Device == null
                || backendContext.Queue == null
                || !FerroSkiaNative.HasGraphiteDawn)
                return null;
            var bc = new FerroSkiaGraphiteDawnBackendContextNative
            {
                Instance = backendContext.Instance,
                Device = backendContext.Device,
                Queue = backendContext.Queue,
                NonYielding = backendContext.NonYielding ? (byte)1 : (byte)0,
            };
            var opt = options.ToNative();
            void* h = FerroSkiaNative.Api->GraphiteContextMakeDawn(&bc, &opt);
            return h != null ? new SKGraphiteContext((nint)h, true, SKGraphiteBackend.Dawn) : null;
        }

        public SKGraphiteRecorder? CreateRecorder(long recorderBudgetBytes = 0)
            => CreateRecorder(recorderBudgetBytes, null, null);

        public SKGraphiteRecorder? CreateRecorder(long recorderBudgetBytes, SKGraphiteFindOrCreateImageDelegate? findOrCreate, Action? findOrCreateDispose)
        {
            if (_handle == IntPtr.Zero || !FerroSkiaNative.HasV3) return null;
            if (findOrCreate != null) throw new NotSupportedException("SKGraphiteContext.CreateRecorder with a function that gives the images is not supported by FerroUI.SkiaSharp yet.");
            void* rec = FerroSkiaNative.Api->GraphiteContextMakeRecorder((void*)_handle, recorderBudgetBytes, 1);
            return rec != null ? new SKGraphiteRecorder((nint)rec, true, _backend, findOrCreateDispose) : null;
        }

        public SKGraphiteInsertStatus InsertRecording(SKGraphiteRecording recording)
        {
            if (_handle == IntPtr.Zero || recording is null || recording._handle == IntPtr.Zero)
                return SKGraphiteInsertStatus.InvalidRecording;
            return InsertRecording(new SKGraphiteInsertRecordingInfo { Recording = recording._handle });
        }

        public SKGraphiteInsertStatus InsertRecording(SKGraphiteInsertRecordingInfo info)
        {
            if (_handle == IntPtr.Zero || info.Recording == IntPtr.Zero || !FerroSkiaNative.HasV3)
                return SKGraphiteInsertStatus.InvalidRecording;
            var ni = info.ToNative();
            return (SKGraphiteInsertStatus)FerroSkiaNative.Api->GraphiteContextInsertRecording((void*)_handle, &ni);
        }

        public bool Submit() => Submit(default);

        public bool Submit(SKGraphiteSubmitInfo submitInfo)
        {
            if (_handle == IntPtr.Zero || !FerroSkiaNative.HasV3) return false;
            var si = submitInfo.ToNative();
            return FerroSkiaNative.Api->GraphiteContextSubmit((void*)_handle, &si) != 0;
        }

        public void PerformDeferredCleanup(TimeSpan duration)
        {
            if (_handle != IntPtr.Zero && FerroSkiaNative.HasV3)
                FerroSkiaNative.Api->GraphiteContextPerformDeferredCleanup((void*)_handle, (long)Math.Max(0, duration.TotalMilliseconds));
        }

        public void DeleteBackendTexture(SKGraphiteBackendTexture backendTexture)
        {
            if (_handle != IntPtr.Zero && backendTexture != null && backendTexture._handle != IntPtr.Zero && FerroSkiaNative.HasV3)
                FerroSkiaNative.Api->GraphiteContextDeleteBackendTexture((void*)_handle, (void*)backendTexture._handle);
        }

        public void CheckAsyncWorkCompletion()
        {
            if (_handle != IntPtr.Zero && FerroSkiaNative.HasV3)
                FerroSkiaNative.Api->GraphiteContextCheckAsyncWork((void*)_handle);
        }

        public void RequestReadPixels(SKSurface surface, SKImageInfo dstInfo, SKRectI srcRect, Action<SKImageReadPixelsResult?> callback)
            => RequestReadPixels(surface, dstInfo, srcRect, SKImageRescaleGamma.Src, SKImageRescaleMode.Nearest, callback);

        public void RequestReadPixels(SKSurface surface, SKImageInfo dstInfo, SKRectI srcRect, SKImageRescaleGamma rescaleGamma, SKImageRescaleMode rescaleMode, Action<SKImageReadPixelsResult?> callback)
        {
            if (callback is null) throw new ArgumentNullException(nameof(callback));
            if (_handle == IntPtr.Zero || surface is null || surface._handle == IntPtr.Zero || dstInfo.IsEmpty || !FerroSkiaNative.HasV3)
            {
                callback(null);
                return;
            }
            if (srcRect.Width != dstInfo.Width || srcRect.Height != dstInfo.Height)
                throw new NotSupportedException("SKGraphiteContext.RequestReadPixels with another size is not supported by FerroUI.SkiaSharp yet.");
            int rb = dstInfo.RowBytes;
            long total = dstInfo.BytesSize64;
            if (rb <= 0 || total <= 0 || total > int.MaxValue) { callback(null); return; }
            var buf = new byte[(int)total];
            var ni = dstInfo.ToNative();
            bool ok;
            fixed (byte* p = buf)
                ok = FerroSkiaNative.Api->GraphiteContextReadPixels((void*)_handle, (void*)surface._handle, &ni, p, (nuint)rb, srcRect.Left, srcRect.Top) != 0;
            callback(ok ? new SKImageReadPixelsResult(dstInfo, buf, rb) : null);
        }

        protected override void DisposeNative()
        {
            if (_handle != IntPtr.Zero && FerroSkiaNative.HasV3)
                FerroSkiaNative.Api->GraphiteContextDestroy((void*)_handle);
        }
    }

    public sealed partial class SKGraphiteImageCache : IDisposable
    {
        private readonly Dictionary<(uint, bool), SKImage> _cache = new();
        private bool _disposed;

        public SKGraphiteImageCache() { }

        public SKImage? FindOrCreate(SKGraphiteRecorder recorder, SKImage image, bool mipmapped)
        {
            if (_disposed || recorder is null || image is null || image._handle == IntPtr.Zero) return null;
            var key = (image.UniqueId, mipmapped);
            if (_cache.TryGetValue(key, out var existing))
                return existing;
            var uploaded = image.ToTextureImage(recorder, mipmapped);
            if (uploaded != null)
                _cache[key] = uploaded;
            return uploaded;
        }

        public void Dispose()
        {
            if (_disposed) return;
            _disposed = true;
            foreach (var img in _cache.Values) img.Dispose();
            _cache.Clear();
        }
    }
}
