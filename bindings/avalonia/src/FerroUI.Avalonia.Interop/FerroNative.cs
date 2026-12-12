using System;
using System.IO;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;

namespace FerroUI.Avalonia.Interop;

/// <summary>
/// Exception raised when a FerroUI native C ABI call returns a negative status code.
/// </summary>
public sealed class FerroInteropException : Exception
{
    public FerroInteropException(int status, string message) : base(message)
    {
        Status = status;
    }

    public int Status { get; }
}

/// <summary>
/// Zero-allocation value wrapper around a 64-bit FerroUI handle (slot + generation).
/// </summary>
public readonly struct FerroHandleRef : IEquatable<FerroHandleRef>
{
    public readonly ulong Handle;

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public FerroHandleRef(ulong handle) => Handle = handle;

    public bool IsNull
    {
        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        get => Handle == 0;
    }

    public bool Equals(FerroHandleRef other) => Handle == other.Handle;
    public override bool Equals(object? obj) => obj is FerroHandleRef other && Handle == other.Handle;
    public override int GetHashCode() => Handle.GetHashCode();
    public static bool operator ==(FerroHandleRef left, FerroHandleRef right) => left.Handle == right.Handle;
    public static bool operator !=(FerroHandleRef left, FerroHandleRef right) => left.Handle != right.Handle;
    public static implicit operator ulong(FerroHandleRef h) => h.Handle;
    public static implicit operator FerroHandleRef(ulong h) => new(h);
}

/// <summary>
/// Exact C layout mirror of `FerroSignalTable` (`src/FerroUI.CApi/signals.rs`).
/// </summary>
[StructLayout(LayoutKind.Sequential)]
public unsafe struct FerroSignalTableNative
{
    public uint Layout;
    public uint Capacity;
    public ulong* Values;
    public ulong* Versions;
    public ulong* Dirty;
    public ulong* Changed;
    public uint* Kinds;
}

/// <summary>
/// Exact C layout mirror of `FerroAvaloniaRing` (`bindings/avalonia/native/src/ring.rs`).
/// </summary>
[StructLayout(LayoutKind.Sequential)]
public unsafe struct FerroAvaloniaRingNative
{
    public uint Layout;
    public uint Capacity;
    public byte* Buffer;
    public uint* WritePos;
    public ulong* AppliedCount;
    public ulong* ErrorCount;
    public int* LastStatus;
}

/// <summary>
/// Exact C layout mirror of `FerroAvaloniaFramebuffer` (`bindings/avalonia/native/src/backend.rs`).
/// </summary>
[StructLayout(LayoutKind.Sequential)]
public unsafe struct FerroAvaloniaFramebufferNative
{
    public uint Width;
    public uint Height;
    public uint Stride;
    public uint Format;
    public ulong Generation;
    public byte* Data;
    public nuint Length;
    public ulong NonBlankPixels;
    public ulong Checksum;

    public readonly ReadOnlySpan<byte> AsBytes() =>
        Data == null || Length == 0 ? ReadOnlySpan<byte>.Empty : new ReadOnlySpan<byte>(Data, (int)Length);

    public readonly ReadOnlySpan<uint> AsBgraPixels() =>
        MemoryMarshal.Cast<byte, uint>(AsBytes());
}

/// <summary>
/// Versioned C ABI function-pointer table mirroring `FerroAvaloniaApiTable` in Rust.
/// Leaf non-reentrant functions use `[SuppressGCTransition]` via `CallConvSuppressGCTransition`;
/// all write / callback-capable functions preserve standard GC transitions to prevent CoreCLR
/// re-entry aborts on `[UnmanagedCallersOnly]` callbacks (#2232 invariant).
/// </summary>
[StructLayout(LayoutKind.Sequential)]
public unsafe struct FerroAvaloniaApiTableNative
{
    public uint Version;
    public uint StructSize;

    // Core lifecycle & diagnostics
    public delegate* unmanaged[Cdecl]<int> Init;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<byte> IsUiThread;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<int> AbiVersion;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<long> ApiFingerprint;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<byte*> LastError;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<int> LastErrorCode;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<void> ClearError;
    public delegate* unmanaged[Cdecl]<int> RunJobs;
    public delegate* unmanaged[Cdecl]<void*, long, int> Post;
    public delegate* unmanaged[Cdecl]<void*, void*, int> PostData;

    // ID resolution
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<byte*, long, long> TypeId;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<byte*, long, long> PropertyId;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<byte*, long, long> EventId;

    // Handles & tree
    public delegate* unmanaged[Cdecl]<long, ulong> Create;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<ulong, int> Retain;
    public delegate* unmanaged[Cdecl]<ulong, int> Release;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<ulong, long> TypeOf;
    public delegate* unmanaged[Cdecl]<ulong, ulong, int> AddChild;
    public delegate* unmanaged[Cdecl]<ulong, ulong, int> RemoveChild;
    public delegate* unmanaged[Cdecl]<ulong, int> Show;
    public delegate* unmanaged[Cdecl]<ulong, int> Close;
    public delegate* unmanaged[Cdecl]<int> Quit;
    public delegate* unmanaged[Cdecl]<ulong, int> Focus;

    // Scalar & UTF-16 property setters/getters
    public delegate* unmanaged[Cdecl]<ulong, long, double, int> SetF64;
    public delegate* unmanaged[Cdecl]<ulong, long, long, int> SetI64;
    public delegate* unmanaged[Cdecl]<ulong, long, byte, int> SetBool;
    public delegate* unmanaged[Cdecl]<ulong, long, ulong, int> SetHandle;
    public delegate* unmanaged[Cdecl]<ulong, long, byte*, long, int> SetStr;
    public delegate* unmanaged[Cdecl]<ulong, long, char*, long, int> SetStr16;
    public delegate* unmanaged[Cdecl]<ulong, long, int> Clear;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<ulong, long, double, double> GetF64Or;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<ulong, long, long, long> GetI64Or;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<ulong, long, byte, byte> GetBoolOr;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<ulong, long, ulong*, int> GetHandle;
    public delegate* unmanaged[Cdecl]<ulong, long, byte*, long, long*, int> GetStr;
    public delegate* unmanaged[Cdecl]<ulong, long, byte*, byte*> GetCStrOr;

    // Events & single-dispatcher subscription
    public delegate* unmanaged[Cdecl]<ulong, long, int> Raise;
    public delegate* unmanaged[Cdecl]<ulong, long, void*, long, long> Subscribe;
    public delegate* unmanaged[Cdecl]<ulong, long, void*, void*, void*, long> SubscribeData;
    public delegate* unmanaged[Cdecl]<ulong, long, long, long> SubscribeDispatch;
    public delegate* unmanaged[Cdecl]<long, int> Unsubscribe;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<ulong, double> EventX;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<ulong, double> EventY;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<long> EventButton;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<byte*> EventKey;

    // Shared-memory signals
    public delegate* unmanaged[Cdecl]<long, FerroSignalTableNative*> SignalTable;
    public delegate* unmanaged[Cdecl]<int, long> SignalNew;
    public delegate* unmanaged[Cdecl]<long, int> SignalFree;
    public delegate* unmanaged[Cdecl]<long, ulong, long, long> SignalBind;
    public delegate* unmanaged[Cdecl]<long, ulong, long, long> SignalWatch;
    public delegate* unmanaged[Cdecl]<long, int> SignalUnbind;
    public delegate* unmanaged[Cdecl]<long> SignalsApply;
    public delegate* unmanaged[Cdecl]<long, byte*, long, int> SignalSetStr;
    public delegate* unmanaged[Cdecl]<long, byte*> SignalGetCStr;

    // Shared-memory frames
    public delegate* unmanaged[Cdecl]<void*, int> FrameDispatcher;
    public delegate* unmanaged[Cdecl]<ulong, byte*, long, int> FrameCommitBytes;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<ulong, long, long, long, long> FrameReuse;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<ulong, long, ulong> FrameFind;
    public delegate* unmanaged[Cdecl]<ulong, int> FrameClear;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<byte*> FrameEventText;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<double> FrameEventF64;

    // Foreign controls & drawing
    public delegate* unmanaged[Cdecl]<byte*, long, int, long> ClassRegister;
    public delegate* unmanaged[Cdecl]<long, void*, int> ClassOnCreate;
    public delegate* unmanaged[Cdecl]<long, void*, int> ClassOnMeasure;
    public delegate* unmanaged[Cdecl]<long, void*, int> ClassOnArrange;
    public delegate* unmanaged[Cdecl]<long, void*, int> ClassOnRender;
    public delegate* unmanaged[Cdecl]<long, void*, int> ClassOnPointer;
    public delegate* unmanaged[Cdecl]<long, void*, int> ClassOnKey;
    public delegate* unmanaged[Cdecl]<ulong, void*, void*, int> ObjectSetData;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<ulong, void*> ObjectData;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<long, long> DrawBrush;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<long, double, long> DrawPen;
    public delegate* unmanaged[Cdecl]<long, double, double, double, double, double, double, long, long, int> DrawRect;
    public delegate* unmanaged[Cdecl]<long, double, double, double, double, long, long, int> DrawEllipse;
    public delegate* unmanaged[Cdecl]<long, double, double, double, double, long, int> DrawLine;
    public delegate* unmanaged[Cdecl]<long, byte*, long, long, long, int> DrawPath;
    public delegate* unmanaged[Cdecl]<long, byte*, long, double, double, double, long, int> DrawText;
    public delegate* unmanaged[Cdecl]<long, double, double, double, double, int> DrawPushClip;
    public delegate* unmanaged[Cdecl]<long, double, double, double, double, double, double, int> DrawPushTransform;
    public delegate* unmanaged[Cdecl]<long, double, int> DrawPushOpacity;
    public delegate* unmanaged[Cdecl]<long, int> DrawPop;

    // Theming & markup
    public delegate* unmanaged[Cdecl]<ulong, byte*, long, int> ThemeSetVariant;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<ulong, byte*> ThemeVariant;
    public delegate* unmanaged[Cdecl]<long, int> ThemeSetAccent;
    public delegate* unmanaged[Cdecl]<ulong, byte*, long, int> StyleClassAdd;
    public delegate* unmanaged[Cdecl]<ulong, byte*, long, int> StyleClassRemove;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<ulong, byte*, long, byte> StyleClassHas;
    public delegate* unmanaged[Cdecl]<ulong, byte*, long, byte, int> PseudoClassSet;
    public delegate* unmanaged[Cdecl]<ulong, ulong, int> StylesAdd;
    public delegate* unmanaged[Cdecl]<byte*, long, ulong> MarkupLoad;
    public delegate* unmanaged[Cdecl]<ulong, byte*, long, ulong> MarkupFind;

    // Timers
    public delegate* unmanaged[Cdecl]<long, void*, long, long> TimerStart;
    public delegate* unmanaged[Cdecl]<long, int> TimerStop;

    // Avalonia shared-memory command ring
    public delegate* unmanaged[Cdecl]<uint, FerroAvaloniaRingNative*> RingInit;
    public delegate* unmanaged[Cdecl]<long> RingFlush;

    // Avalonia multi-backend router & headless shared-memory framebuffer
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<ulong> Capabilities;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<int> ActiveWindowing;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<int> ActiveRenderer;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<int> ActiveTheme;
    public delegate* unmanaged[Cdecl]<int, int, int, ulong, int> InitBackend;
    public delegate* unmanaged[Cdecl]<int, int> SetTheme;
    public delegate* unmanaged[Cdecl]<ulong, int> WindowShow;
    public delegate* unmanaged[Cdecl]<ulong, double, double, int> WindowLayout;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<ulong, double*, double*, double*, double*, int> ElementBounds;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<ulong, double*, double*, int> ElementDesiredSize;
    public delegate* unmanaged[Cdecl]<ulong, FerroAvaloniaFramebufferNative*, int> WindowRenderCapture;
    public delegate* unmanaged[Cdecl]<byte*, long, int> SaveLastPng;
    public delegate* unmanaged[Cdecl]<ulong, int, double, double, int, uint, int> HeadlessMouse;
    public delegate* unmanaged[Cdecl]<ulong, byte*, long, int> HeadlessTextInput;
    public delegate* unmanaged[Cdecl]<int, int> HeadlessTick;

    // Batch creation & crate metadata
    public delegate* unmanaged[Cdecl]<long*, long, ulong*, long> BatchCreate;
    public delegate* unmanaged[Cdecl]<byte*, long, ulong> CreateByName;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<long> RegisteredTypeCount;
}

/// <summary>
/// Primary native bridge loader and fast-path entry point for `libferroui_avalonia`.
/// </summary>
public static unsafe partial class FerroNative
{
    public const string LibraryName = "ferroui_avalonia";
    public const int FerroOk = 0;
    public const int FerroBufferTooSmall = -14;

    private static FerroAvaloniaApiTableNative* _api;
    private static bool _attemptedLoad;
    private static string? _loadedLibraryPath;

    [LibraryImport(LibraryName, EntryPoint = "ferro_avalonia_api_table")]
    private static partial FerroAvaloniaApiTableNative* ferro_avalonia_api_table();

#pragma warning disable CA2255
    [ModuleInitializer]
    internal static void RegisterResolver()
    {
        NativeLibrary.SetDllImportResolver(typeof(FerroNative).Assembly, ResolveLibrary);
    }
#pragma warning restore CA2255

    private static IntPtr ResolveLibrary(string libraryName, Assembly assembly, DllImportSearchPath? searchPath)
    {
        if (libraryName != LibraryName)
            return IntPtr.Zero;

        var env = Environment.GetEnvironmentVariable("FERROUI_AVALONIA_LIBRARY")
                  ?? Environment.GetEnvironmentVariable("FERROUI_LIBRARY");
        if (!string.IsNullOrEmpty(env) && File.Exists(env) && NativeLibrary.TryLoad(env, out var handle))
        {
            _loadedLibraryPath = env;
            return handle;
        }

        var fileName = OperatingSystem.IsWindows() ? "ferroui_avalonia.dll"
            : OperatingSystem.IsMacOS() ? "libferroui_avalonia.dylib"
            : "libferroui_avalonia.so";

        var rid = RuntimeInformation.RuntimeIdentifier;
        var arch = RuntimeInformation.ProcessArchitecture switch
        {
            Architecture.X64 => "x64",
            Architecture.Arm64 => "arm64",
            Architecture.Wasm => "wasm",
            _ => "x64",
        };
        var osPrefix = OperatingSystem.IsWindows() ? "win"
            : OperatingSystem.IsMacOS() ? "osx"
            : OperatingSystem.IsAndroid() ? "android"
            : OperatingSystem.IsIOS() ? "ios"
            : OperatingSystem.IsBrowser() ? "browser"
            : "linux";
        var portableRid = $"{osPrefix}-{arch}";

        var baseDir = AppContext.BaseDirectory;
        var cwd = Environment.CurrentDirectory;
        ReadOnlySpan<string> candidates =
        [
            Path.Combine(baseDir, fileName),
            Path.Combine(baseDir, "runtimes", rid, "native", fileName),
            Path.Combine(baseDir, "runtimes", portableRid, "native", fileName),
            Path.Combine(cwd, fileName),
            Path.Combine(cwd, "runtimes", portableRid, "native", fileName),
        ];

        foreach (var candidate in candidates)
        {
            if (File.Exists(candidate) && NativeLibrary.TryLoad(candidate, out handle))
            {
                _loadedLibraryPath = candidate;
                return handle;
            }
        }

        // Walk upward to locate workspace target/release or target/debug during local dev/tests.
        var dir = new DirectoryInfo(baseDir);
        for (int depth = 0; depth < 10 && dir != null; depth++, dir = dir.Parent)
        {
            foreach (var profile in new[] { "release", "debug" })
            {
                var p = Path.Combine(dir.FullName, "target", profile, fileName);
                if (File.Exists(p) && NativeLibrary.TryLoad(p, out handle))
                {
                    _loadedLibraryPath = p;
                    return handle;
                }
            }
        }

        if (NativeLibrary.TryLoad(libraryName, assembly, searchPath, out handle))
        {
            _loadedLibraryPath = libraryName;
            return handle;
        }

        return IntPtr.Zero;
    }

    public static string? LoadedLibraryPath => _loadedLibraryPath;

    public static bool IsAvailable
    {
        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        get
        {
            if (_api != null) return true;
            if (_attemptedLoad) return false;
            return TryEnsureLoaded();
        }
    }

    public static FerroAvaloniaApiTableNative* Api
    {
        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        get
        {
            if (_api != null) return _api;
            EnsureLoaded();
            return _api;
        }
    }

    public static bool TryEnsureLoaded()
    {
        if (_api != null) return true;
        _attemptedLoad = true;
        try
        {
            var table = ferro_avalonia_api_table();
            if (table == null || table->Version != 1)
                return false;
            _api = table;
            return true;
        }
        catch
        {
            return false;
        }
    }

    public static void EnsureLoaded()
    {
        if (!TryEnsureLoaded())
            throw new DllNotFoundException($"Failed to load native FerroUI library '{LibraryName}'. Set FERROUI_AVALONIA_LIBRARY or install FerroUI.Avalonia.Native.<rid>.");
    }

    public static bool IsUiThread => IsAvailable && _api->IsUiThread() != 0;

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void EnsureUiInitialized()
    {
        if (!IsAvailable) return;
        if (_api->IsUiThread() == 0)
        {
            Check(_api->Init());
        }
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void Check(int status)
    {
        if (status != FerroOk)
            ThrowError(status);
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    private static void ThrowError(int status)
    {
        var msg = _api != null ? Marshal.PtrToStringUTF8((IntPtr)_api->LastError()) : null;
        throw new FerroInteropException(status, msg ?? $"FerroUI C ABI error ({status})");
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void SetString16(ulong handle, long propertyId, string? value)
    {
        var s = value ?? string.Empty;
        fixed (char* ptr = s)
        {
            Check(Api->SetStr16(handle, propertyId, ptr, s.Length));
        }
    }

    public static string GetString(ulong handle, long propertyId)
    {
        var api = Api;
        byte* stack = stackalloc byte[256];
        long len = 0;
        var st = api->GetStr(handle, propertyId, stack, 256, &len);
        if (st == FerroBufferTooSmall && len > 0)
        {
            var rented = new byte[len + 1];
            fixed (byte* ptr = rented)
            {
                st = api->GetStr(handle, propertyId, ptr, rented.Length, &len);
                return st == FerroOk ? System.Text.Encoding.UTF8.GetString(ptr, (int)len) : string.Empty;
            }
        }
        return st == FerroOk ? System.Text.Encoding.UTF8.GetString(stack, (int)len) : string.Empty;
    }

    public static long ResolveTypeId(string name)
    {
        Span<byte> utf8 = stackalloc byte[256];
        int len = System.Text.Encoding.UTF8.GetBytes(name, utf8);
        fixed (byte* ptr = utf8)
        {
            return Api->TypeId(ptr, len);
        }
    }

    public static long ResolvePropertyId(string name)
    {
        Span<byte> utf8 = stackalloc byte[256];
        int len = System.Text.Encoding.UTF8.GetBytes(name, utf8);
        fixed (byte* ptr = utf8)
        {
            return Api->PropertyId(ptr, len);
        }
    }

    public static long ResolveEventId(string name)
    {
        Span<byte> utf8 = stackalloc byte[256];
        int len = System.Text.Encoding.UTF8.GetBytes(name, utf8);
        fixed (byte* ptr = utf8)
        {
            return Api->EventId(ptr, len);
        }
    }

    public static ulong CreateByName(string typeName)
    {
        Span<byte> utf8 = stackalloc byte[256];
        int len = System.Text.Encoding.UTF8.GetBytes(typeName, utf8);
        fixed (byte* ptr = utf8)
        {
            return Api->CreateByName(ptr, len);
        }
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static ulong Create(long typeId) => Api->Create(typeId);

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void SetF64(ulong handle, long propertyId, double value) => Api->SetF64(handle, propertyId, value);

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void SetI64(ulong handle, long propertyId, long value) => Api->SetI64(handle, propertyId, value);

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void SetBool(ulong handle, long propertyId, bool value) => Api->SetBool(handle, propertyId, value ? (byte)1 : (byte)0);

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void SetHandle(ulong handle, long propertyId, ulong valueHandle) => Api->SetHandle(handle, propertyId, valueHandle);

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void SetStr16(ulong handle, long propertyId, string? value)
    {
        var s = value ?? string.Empty;
        fixed (char* ptr = s)
        {
            Api->SetStr16(handle, propertyId, ptr, s.Length);
        }
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void Clear(ulong handle, long propertyId) => Api->Clear(handle, propertyId);

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void AddChild(ulong parent, ulong child) => Api->AddChild(parent, child);

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void RemoveChild(ulong parent, ulong child) => Api->RemoveChild(parent, child);

    public static void StyleClassAdd(ulong handle, string className)
    {
        Span<byte> utf8 = stackalloc byte[256];
        int len = System.Text.Encoding.UTF8.GetBytes(className, utf8);
        fixed (byte* ptr = utf8) Api->StyleClassAdd(handle, ptr, len);
    }

    public static void StyleClassRemove(ulong handle, string className)
    {
        Span<byte> utf8 = stackalloc byte[256];
        int len = System.Text.Encoding.UTF8.GetBytes(className, utf8);
        fixed (byte* ptr = utf8) Api->StyleClassRemove(handle, ptr, len);
    }

    public static void SetPseudoClass(ulong handle, string pseudoClass, bool active)
    {
        Span<byte> utf8 = stackalloc byte[256];
        int len = System.Text.Encoding.UTF8.GetBytes(pseudoClass, utf8);
        fixed (byte* ptr = utf8) Api->PseudoClassSet(handle, ptr, len, active ? (byte)1 : (byte)0);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void InvalidateVisual(ulong handle)
    {
        var ring = FerroSharedRing.GetOrInit();
        ring.EnqueueInvalidate(handle, FerroSharedRing.OpInvalidateVisual);
        if (!ring.IsBatching) ring.Flush();
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void InvalidateMeasure(ulong handle)
    {
        var ring = FerroSharedRing.GetOrInit();
        ring.EnqueueInvalidate(handle, FerroSharedRing.OpInvalidateMeasure);
        if (!ring.IsBatching) ring.Flush();
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void InvalidateArrange(ulong handle)
    {
        var ring = FerroSharedRing.GetOrInit();
        ring.EnqueueInvalidate(handle, FerroSharedRing.OpInvalidateArrange);
        if (!ring.IsBatching) ring.Flush();
    }

    public static void DrawRect(long ctx, double x, double y, double w, double h, double rx, double ry, uint fillArgb, uint strokeArgb, double thickness)
    {
        var api = Api;
        long brush = fillArgb != 0 ? api->DrawBrush(fillArgb) : 0;
        long pen = strokeArgb != 0 && thickness > 0 ? api->DrawPen(strokeArgb, thickness) : 0;
        api->DrawRect(ctx, x, y, w, h, rx, ry, brush, pen);
    }

    public static void DrawEllipse(long ctx, double cx, double cy, double rx, double ry, uint fillArgb, uint strokeArgb, double thickness)
    {
        var api = Api;
        long brush = fillArgb != 0 ? api->DrawBrush(fillArgb) : 0;
        long pen = strokeArgb != 0 && thickness > 0 ? api->DrawPen(strokeArgb, thickness) : 0;
        api->DrawEllipse(ctx, cx, cy, rx, ry, brush, pen);
    }

    public static void DrawLine(long ctx, double x1, double y1, double x2, double y2, uint strokeArgb, double thickness)
    {
        var api = Api;
        long pen = strokeArgb != 0 && thickness > 0 ? api->DrawPen(strokeArgb, thickness) : 0;
        api->DrawLine(ctx, x1, y1, x2, y2, pen);
    }

    public static void DrawPath(long ctx, string pathData, uint fillArgb, uint strokeArgb, double thickness)
    {
        var api = Api;
        long brush = fillArgb != 0 ? api->DrawBrush(fillArgb) : 0;
        long pen = strokeArgb != 0 && thickness > 0 ? api->DrawPen(strokeArgb, thickness) : 0;
        var bytes = System.Text.Encoding.UTF8.GetBytes(pathData);
        fixed (byte* ptr = bytes) api->DrawPath(ctx, ptr, bytes.Length, brush, pen);
    }
}
