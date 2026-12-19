using System;
using System.Buffers;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.IO;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;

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
/// Versioned C ABI function-pointer table mirroring `FerroAvaloniaApiTable` (v2) in Rust.
/// Leaf non-reentrant functions use `[SuppressGCTransition]`; callback-capable functions
/// preserve standard GC transitions (#2232 invariant).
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

    // v2: Desktop run loop, animation frames, custom fonts, zero-parse native setters
    public delegate* unmanaged[Cdecl]<ulong, int> RunLoop;
    public delegate* unmanaged[Cdecl]<int> StopLoop;
    public delegate* unmanaged[Cdecl]<ulong, void*, long, int> RequestAnimationFrame;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<ulong, double> RenderScaling;
    public delegate* unmanaged[Cdecl]<byte*, long, byte*, long, int> AddFontBytes;
    public delegate* unmanaged[Cdecl]<ulong, int, uint, byte, int> SetSolidBrush;
    public delegate* unmanaged[Cdecl]<ulong, int, double, double, byte, double, double, byte, int, double*, uint*, int, int> SetLinearGradient;
    public delegate* unmanaged[Cdecl]<ulong, int, double, double, double, double, int> SetThickness;
    public delegate* unmanaged[Cdecl]<ulong, double, double, double, double, int> SetCornerRadius;
    public delegate* unmanaged[Cdecl]<ulong, double, double, double, double, uint, byte, int> SetBoxShadow;
    public delegate* unmanaged[Cdecl]<ulong, double, double, double, double, double, int> SetTransform;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<ulong, void> ReleaseTransformCache;
    public delegate* unmanaged[Cdecl]<ulong, byte, byte*, long, int> GridSetDefs;
    public delegate* unmanaged[Cdecl]<ulong, int, int, int, int, int> GridSetCell;
    public delegate* unmanaged[Cdecl]<ulong, double, double, int> CanvasSetPos;
    public delegate* unmanaged[Cdecl]<ulong, int, ulong, int> PanelInsertChild;
    public delegate* unmanaged[Cdecl]<ulong, int, int, int> PanelMoveChild;
    public delegate* unmanaged[Cdecl]<ulong, int> PanelClear;
    public delegate* unmanaged[Cdecl]<ulong, int, int> SetTextTrimming;
    public delegate* unmanaged[Cdecl]<int, int, int, byte*, long, byte, ulong> BitmapCreateRgba;
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<ulong, void> BitmapRelease;
    public delegate* unmanaged[Cdecl]<ulong, ulong, int> ImageSetBitmap;
    public delegate* unmanaged[Cdecl]<ulong, ulong*, int, int> TextBlockSetInlines;
    public delegate* unmanaged[Cdecl]<ulong, byte*, long, int, int> PathSetData;
    public delegate* unmanaged[Cdecl]<ulong, double, double, int> ScrollSetOffset;
    public delegate* unmanaged[Cdecl]<ulong, int> ScrollToEnd;
    public delegate* unmanaged[Cdecl]<ulong, void*, long, int> ScrollOnChanged;
    public delegate* unmanaged[Cdecl]<ulong, int, int> Invalidate;
    public delegate* unmanaged[Cdecl]<ulong, FerroAvaloniaFramebufferNative*, int> WindowRenderFast;
    public delegate* unmanaged[Cdecl]<ulong, double, double, int> ElementMeasure;
    public delegate* unmanaged[Cdecl]<ulong, double, double, double, double, int> ElementArrange;

    // v3: Unified Skia C ABI table & live Skia ICustomDrawOperation bridge
    public delegate* unmanaged[Cdecl, SuppressGCTransition]<void*> SkiaApiTable;
    public delegate* unmanaged[Cdecl]<int, void*, void*, void*, void*, void*, ulong> CustomCreate;
    public delegate* unmanaged[Cdecl]<long, double, double, double, double, long, void*, void*, void*, int> CtxDrawCustom;
    public delegate* unmanaged[Cdecl]<long, double, double, double, double, double, double, uint, uint, double, int> CtxDrawRect;
    public delegate* unmanaged[Cdecl]<long, double, double, double, double, uint, uint, double, int> CtxDrawEllipse;
    public delegate* unmanaged[Cdecl]<long, double, double, double, double, uint, double, int> CtxDrawLine;
    public delegate* unmanaged[Cdecl]<long, byte*, long, uint, uint, double, int> CtxDrawPath;
    public delegate* unmanaged[Cdecl]<long, byte*, long, double, double, double, uint, int> CtxDrawText;
    public delegate* unmanaged[Cdecl]<long, double, double, double, double, int> CtxPushClip;
    public delegate* unmanaged[Cdecl]<long, double, double, double, double, double, double, int> CtxPushTransform;
    public delegate* unmanaged[Cdecl]<long, double, int> CtxPushOpacity;
    public delegate* unmanaged[Cdecl]<long, int> CtxPop;

    // v4: Batched handle release (`unsafe extern "C" fn(*const FerroHandle, i64) -> i64`)
    public delegate* unmanaged[Cdecl]<ulong*, long, long> BatchRelease;

    // v5: gradient fills of the shapes a control draws itself, and the pending layout of a root
    public delegate* unmanaged[Cdecl]<long, double*, byte, byte, int, double, double*, uint*, int, int> CtxFillLinearGradient;
    public delegate* unmanaged[Cdecl]<ulong, int> ElementUpdateLayout;
}

/// <summary>
/// Primary native bridge loader and fast-path entry point for `libferroui_avalonia`.
/// </summary>
public static unsafe partial class FerroNative
{
    public const string LibraryName = "ferroui_avalonia";
    public const int FerroOk = 0;
    public const int FerroBufferTooSmall = -14;

    public const int BrushBackground = 0;
    public const int BrushForeground = 1;
    public const int BrushBorder = 2;
    public const int BrushStroke = 3;
    public const int BrushFill = 4;

    public const int ThicknessMargin = 0;
    public const int ThicknessPadding = 1;
    public const int ThicknessBorder = 2;

    private static readonly Lock s_loadLock = new();
    private static nint _apiPtr;
    private static volatile bool _attemptedLoad;
    private static string? _loadedLibraryPath;
    [ThreadStatic]
    private static byte t_isUiThread;

    // Single-trampoline callback tables for RequestAnimationFrame, ScrollChanged, and Post
    private static readonly ConcurrentDictionary<long, Action<TimeSpan>> s_animCallbacks = new();
    private static long s_nextAnimToken;
    // Stores either WeakReference<Action<...>> (anchored to Target via CWT so ScrollViewer isn't leaked)
    // or a static Action<...> directly.
    private static readonly ConcurrentDictionary<long, object> s_scrollCallbacks = new();
    private static readonly ConcurrentDictionary<ulong, long> s_scrollTokenByHandle = new();
    private static readonly ConditionalWeakTable<object, List<Delegate>> s_scrollAnchors = new();
    private static long s_nextScrollToken;
    private static readonly ConcurrentDictionary<long, Action> s_postCallbacks = new();
    private static long s_nextPostToken;

    [LibraryImport(LibraryName, EntryPoint = "ferro_avalonia_api_table")]
    private static partial FerroAvaloniaApiTableNative* ferro_avalonia_api_table();

#pragma warning disable CA2255
    [ModuleInitializer]
    internal static void RegisterResolver()
    {
        NativeLibrary.SetDllImportResolver(typeof(FerroNative).Assembly, ResolveLibrary);
    }
#pragma warning restore CA2255

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    private static void OnAnimFrameTrampoline(long token, long ticks)
    {
        try
        {
            FerroSharedRing.FlushIfPending();
            FerroHandleRegistry.DrainPendingReleases();
            if (s_animCallbacks.TryRemove(token, out var cb))
            {
                using (FerroSharedRing.GetOrInit().BeginBatch())
                {
                    cb(TimeSpan.FromTicks(ticks));
                }
            }
            if (FerroSharedRing.TryGetExisting() is { HasPending: true, IsBatching: false } ring)
            {
                ring.Flush();
            }
        }
        catch (Exception ex)
        {
            Console.Error.WriteLine($"FerroUI.Avalonia animation frame error: {ex}");
        }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    private static void OnScrollChangedTrampoline(long token, double dx, double dy, double dex, double dey, double dvx, double dvy)
    {
        try
        {
            if (s_scrollCallbacks.TryGetValue(token, out var entry))
            {
                if (entry is Action<double, double, double, double, double, double> staticCb)
                {
                    staticCb(dx, dy, dex, dey, dvx, dvy);
                }
                else if (entry is WeakReference<Action<double, double, double, double, double, double>> wr)
                {
                    if (wr.TryGetTarget(out var cb))
                        cb(dx, dy, dex, dey, dvx, dvy);
                    else
                        s_scrollCallbacks.TryRemove(token, out _);
                }
            }
        }
        catch (Exception ex)
        {
            Console.Error.WriteLine($"FerroUI.Avalonia scroll callback error: {ex}");
        }
    }

    internal static void RemoveScrollCallbackForHandle(ulong handle)
    {
        if (handle != 0 && s_scrollTokenByHandle.TryRemove(handle, out var token))
        {
            s_scrollCallbacks.TryRemove(token, out _);
        }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    private static long OnPostTrampoline(long token)
    {
        try
        {
            if (s_postCallbacks.TryRemove(token, out var cb))
            {
                cb();
            }
        }
        catch (Exception ex)
        {
            Console.Error.WriteLine($"FerroUI.Avalonia post callback error: {ex}");
        }
        return 0;
    }

    /// <summary>Returns the canonical portable .NET RID for the current process (e.g. linux-x64, win-arm64, osx-arm64, android-arm64, ios-arm64, iossimulator-arm64, browser-wasm).</summary>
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

    private static IntPtr ResolveLibrary(string libraryName, Assembly assembly, DllImportSearchPath? searchPath)
    {
        if (libraryName != LibraryName)
            return IntPtr.Zero;

        // 1. Explicit environment override
        var env = Environment.GetEnvironmentVariable("FERROUI_AVALONIA_LIBRARY")
                  ?? Environment.GetEnvironmentVariable("FERROUI_LIBRARY");
        if (!string.IsNullOrEmpty(env) && File.Exists(env) && NativeLibrary.TryLoad(env, out var handle))
        {
            _loadedLibraryPath = env;
            return handle;
        }

        // 2. Static-linked NativeAOT / iOS / Browser WASM (__Internal main program symbol)
        try
        {
            var mainProgram = NativeLibrary.GetMainProgramHandle();
            if (mainProgram != IntPtr.Zero && NativeLibrary.TryGetExport(mainProgram, "ferro_avalonia_api_table", out _))
            {
                _loadedLibraryPath = "__Internal";
                return mainProgram;
            }
        }
        catch
        {
            // GetMainProgramHandle may not be supported on some hosts
        }

        var fileName = OperatingSystem.IsWindows() ? "ferroui_avalonia.dll"
            : OperatingSystem.IsMacOS() ? "libferroui_avalonia.dylib"
            : "libferroui_avalonia.so";

        var rid = RuntimeInformation.RuntimeIdentifier;
        var portableRid = CurrentPortableRid;

        // 3. Packaged NuGet runtimes/<rid>/native & app output directory (plus macOS .app Frameworks)
        var baseDir = AppContext.BaseDirectory;
        var cwd = Environment.CurrentDirectory;
        var macFrameworks = OperatingSystem.IsMacOS()
            ? Path.GetFullPath(Path.Combine(baseDir, "..", "Frameworks", fileName))
            : string.Empty;

        ReadOnlySpan<string> candidates =
        [
            Path.Combine(baseDir, fileName),
            Path.Combine(baseDir, "runtimes", rid, "native", fileName),
            Path.Combine(baseDir, "runtimes", portableRid, "native", fileName),
            macFrameworks,
            Path.Combine(cwd, fileName),
            Path.Combine(cwd, "runtimes", rid, "native", fileName),
            Path.Combine(cwd, "runtimes", portableRid, "native", fileName),
        ];

        foreach (var candidate in candidates)
        {
            if (!string.IsNullOrEmpty(candidate) && File.Exists(candidate) && NativeLibrary.TryLoad(candidate, out handle))
            {
                _loadedLibraryPath = candidate;
                return handle;
            }
        }

        // 4. Default OS / APK / @rpath loader (Android APK lib/<abi>/, system LD_LIBRARY_PATH, DYLD_LIBRARY_PATH, PATH)
        if (NativeLibrary.TryLoad(fileName, assembly, searchPath, out handle))
        {
            _loadedLibraryPath = fileName;
            return handle;
        }
        if (NativeLibrary.TryLoad(libraryName, assembly, searchPath, out handle))
        {
            _loadedLibraryPath = libraryName;
            return handle;
        }

        // 5. Developer workspace target/{release-unwind,release,dist,debug} fallback
        var dir = new DirectoryInfo(baseDir);
        for (int depth = 0; depth < 10 && dir != null; depth++, dir = dir.Parent)
        {
            foreach (var profile in new[] { "release-unwind", "release", "dist", "debug" })
            {
                var p = Path.Combine(dir.FullName, "target", profile, fileName);
                if (File.Exists(p) && NativeLibrary.TryLoad(p, out handle))
                {
                    _loadedLibraryPath = p;
                    return handle;
                }
            }
        }

        return IntPtr.Zero;
    }

    public static string? LoadedLibraryPath => _loadedLibraryPath;

    public static bool IsAvailable
    {
        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        get
        {
            if (Volatile.Read(ref _apiPtr) != 0) return true;
            if (_attemptedLoad) return false;
            return TryEnsureLoaded();
        }
    }

    public static FerroAvaloniaApiTableNative* Api
    {
        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        get
        {
            var ptr = Volatile.Read(ref _apiPtr);
            if (ptr != 0) return (FerroAvaloniaApiTableNative*)ptr;
            EnsureLoaded();
            return (FerroAvaloniaApiTableNative*)Volatile.Read(ref _apiPtr);
        }
    }

    public static bool TryEnsureLoaded()
    {
        if (Volatile.Read(ref _apiPtr) != 0) return true;
        lock (s_loadLock)
        {
            if (Volatile.Read(ref _apiPtr) != 0) return true;
            if (_attemptedLoad) return false;
            long fingerprint = FerroIds.Fingerprint;
            try
            {
                var table = ferro_avalonia_api_table();
                uint minV3Size = (uint)Marshal.OffsetOf<FerroAvaloniaApiTableNative>(nameof(FerroAvaloniaApiTableNative.BatchRelease));
                if (table != null && table->Version >= 3 && table->StructSize >= minV3Size)
                {
                    fingerprint = table->ApiFingerprint();
                    if (fingerprint == FerroIds.Fingerprint)
                    {
                        Volatile.Write(ref _apiPtr, (nint)table);
                        _attemptedLoad = true;
                        return true;
                    }
                }
            }
            catch
            {
                // Native library not present in compile/metadata-only contexts
            }
            // The numbers of the types, properties and events belong to one build of the library:
            // with another one, values would go to other properties without any error.
            if (fingerprint != FerroIds.Fingerprint)
            {
                throw new InvalidOperationException(
                    $"The native library '{LibraryName}' and the managed assemblies are of different builds of FerroUI " +
                    $"(API fingerprint {fingerprint}, expected {FerroIds.Fingerprint}). Use packages of the same version.");
            }
            _attemptedLoad = true;
            return false;
        }
    }

    public static bool HasV3 => IsAvailable && Api->Version >= 3;
    public static bool HasV4 => IsAvailable && Api->Version >= 4 && Api->StructSize >= (uint)sizeof(FerroAvaloniaApiTableNative);

    public static void EnsureLoaded()
    {
        if (!TryEnsureLoaded())
        {
            var rid = CurrentPortableRid;
            throw new DllNotFoundException(
                $"Failed to load native FerroUI library '{LibraryName}' for RID '{rid}' (ABI table v3+ required). " +
                $"Install NuGet package 'FerroUI.Avalonia.Native.{rid}' (or umbrella 'FerroUI.Avalonia.Native') " +
                $"or set FERROUI_AVALONIA_LIBRARY to the native binary path.");
        }
    }

    public static bool IsUiThread
    {
        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        get
        {
            if (t_isUiThread != 0) return true;
            var ptr = Volatile.Read(ref _apiPtr);
            if (ptr == 0 && !TryEnsureLoaded()) return false;
            ptr = Volatile.Read(ref _apiPtr);
            if (ptr != 0 && ((FerroAvaloniaApiTableNative*)ptr)->IsUiThread() != 0)
            {
                t_isUiThread = 1;
                return true;
            }
            return false;
        }
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void EnsureUiInitialized()
    {
        if (t_isUiThread != 0) return;
        if (!IsAvailable) return;
        var api = Api;
        if (api->IsUiThread() == 0)
        {
            Check(api->Init());
        }
        t_isUiThread = 1;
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
        var ptr = Volatile.Read(ref _apiPtr);
        var msg = ptr != 0 ? Marshal.PtrToStringUTF8((IntPtr)((FerroAvaloniaApiTableNative*)ptr)->LastError()) : null;
        throw new FerroInteropException(status, msg ?? $"FerroUI C ABI error ({status})");
    }

    private delegate TResult Utf8SpanCallback<TResult>(byte* ptr, int len);

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    private static TResult WithUtf8<TResult>(string s, Utf8SpanCallback<TResult> cb)
    {
        int maxBytes = Encoding.UTF8.GetMaxByteCount(s.Length);
        if (maxBytes <= 256)
        {
            Span<byte> buf = stackalloc byte[256];
            int len = Encoding.UTF8.GetBytes(s, buf);
            fixed (byte* ptr = buf)
            {
                return cb(ptr, len);
            }
        }
        var rented = ArrayPool<byte>.Shared.Rent(maxBytes);
        try
        {
            int len = Encoding.UTF8.GetBytes(s, rented);
            fixed (byte* ptr = rented)
            {
                return cb(ptr, len);
            }
        }
        finally
        {
            ArrayPool<byte>.Shared.Return(rented);
        }
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    internal static TResult WithUtf8<TState, TResult>(string s, TState state, delegate*<byte*, int, TState, TResult> cb)
    {
        int maxBytes = Encoding.UTF8.GetMaxByteCount(s.Length);
        if (maxBytes <= 256)
        {
            Span<byte> buf = stackalloc byte[256];
            int len = Encoding.UTF8.GetBytes(s, buf);
            fixed (byte* ptr = buf)
            {
                return cb(ptr, len, state);
            }
        }
        var rented = ArrayPool<byte>.Shared.Rent(maxBytes);
        try
        {
            int len = Encoding.UTF8.GetBytes(s, rented);
            fixed (byte* ptr = rented)
            {
                return cb(ptr, len, state);
            }
        }
        finally
        {
            ArrayPool<byte>.Shared.Return(rented);
        }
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
            var rented = ArrayPool<byte>.Shared.Rent((int)len + 1);
            try
            {
                fixed (byte* ptr = rented)
                {
                    st = api->GetStr(handle, propertyId, ptr, rented.Length, &len);
                    return st == FerroOk ? Encoding.UTF8.GetString(ptr, (int)len) : string.Empty;
                }
            }
            finally
            {
                ArrayPool<byte>.Shared.Return(rented);
            }
        }
        return st == FerroOk ? Encoding.UTF8.GetString(stack, (int)len) : string.Empty;
    }

    public static long ResolveTypeId(string name) => WithUtf8(name, static (ptr, len) => Api->TypeId(ptr, len));
    public static long ResolvePropertyId(string name) => WithUtf8(name, static (ptr, len) => Api->PropertyId(ptr, len));
    public static long ResolveEventId(string name) => WithUtf8(name, static (ptr, len) => Api->EventId(ptr, len));
    public static ulong CreateByName(string typeName) => WithUtf8(typeName, static (ptr, len) => Api->CreateByName(ptr, len));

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

    private static int StyleClassAddCore(byte* ptr, int len, ulong handle) => Api->StyleClassAdd(handle, ptr, len);
    private static int StyleClassRemoveCore(byte* ptr, int len, ulong handle) => Api->StyleClassRemove(handle, ptr, len);
    private static int PseudoClassSetCore(byte* ptr, int len, (ulong Handle, byte Active) s) => Api->PseudoClassSet(s.Handle, ptr, len, s.Active);

    public static void StyleClassAdd(ulong handle, string className)
        => WithUtf8(className, handle, &StyleClassAddCore);

    public static void StyleClassRemove(ulong handle, string className)
        => WithUtf8(className, handle, &StyleClassRemoveCore);

    public static void SetPseudoClass(ulong handle, string pseudoClass, bool active)
        => WithUtf8(pseudoClass, (handle, active ? (byte)1 : (byte)0), &PseudoClassSetCore);

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void InvalidateVisual(ulong handle)
    {
        if (handle == 0 || !IsAvailable) return;
        if (FerroSharedRing.ActiveBatchRing is { } ring)
            ring.EnqueueInvalidate(handle, FerroSharedRing.OpInvalidateVisual);
        else
            Api->Invalidate(handle, 0);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void InvalidateMeasure(ulong handle)
    {
        if (handle == 0 || !IsAvailable) return;
        if (FerroSharedRing.ActiveBatchRing is { } ring)
            ring.EnqueueInvalidate(handle, FerroSharedRing.OpInvalidateMeasure);
        else
            Api->Invalidate(handle, 1);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void InvalidateArrange(ulong handle)
    {
        if (handle == 0 || !IsAvailable) return;
        if (FerroSharedRing.ActiveBatchRing is { } ring)
            ring.EnqueueInvalidate(handle, FerroSharedRing.OpInvalidateArrange);
        else
            Api->Invalidate(handle, 2);
    }

    // --- v2 fast-path wrappers ---

    public static void RunLoop(ulong windowHandle)
    {
        if (!IsAvailable) return;
        FerroSharedRing.TryGetExisting()?.Flush();
        Check(Api->RunLoop(windowHandle));
    }

    public static void StopLoop()
    {
        if (IsAvailable) Api->StopLoop();
    }

    public static void RequestAnimationFrame(ulong topLevelHandle, Action<TimeSpan> callback)
    {
        if (topLevelHandle == 0 || callback is null || !IsAvailable) return;
        var token = Interlocked.Increment(ref s_nextAnimToken);
        s_animCallbacks[token] = callback;
        var st = Api->RequestAnimationFrame(
            topLevelHandle,
            (void*)(delegate* unmanaged[Cdecl]<long, long, void>)&OnAnimFrameTrampoline,
            token);
        if (st != FerroOk)
            s_animCallbacks.TryRemove(token, out _);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static double GetRenderScaling(ulong topLevelHandle)
        => topLevelHandle != 0 && IsAvailable ? Api->RenderScaling(topLevelHandle) : 1.0;

    public static void PostToUiThread(Action callback)
    {
        if (callback is null || !IsAvailable) return;
        var token = Interlocked.Increment(ref s_nextPostToken);
        s_postCallbacks[token] = callback;
        var st = Api->Post((void*)(delegate* unmanaged[Cdecl]<long, long>)&OnPostTrampoline, token);
        if (st != FerroOk)
            s_postCallbacks.TryRemove(token, out _);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void RunNativeJobs()
    {
        if (IsUiThread)
        {
            FerroSharedRing.FlushIfPending();
            FerroHandleRegistry.DrainPendingReleases();
            Api->RunJobs();
        }
    }

    private static int AddFontBytesCore(byte* uptr, int ulen, (nint Data, int Len) s)
        => Api->AddFontBytes(uptr, ulen, (byte*)s.Data, s.Len);

    public static bool AddFontBytes(string uri, ReadOnlySpan<byte> bytes)
    {
        if (bytes.IsEmpty || !IsAvailable) return false;
        fixed (byte* dataPtr = bytes)
        {
            return WithUtf8(uri, ((nint)dataPtr, bytes.Length), &AddFontBytesCore) == FerroOk;
        }
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void SetSolidBrush(ulong handle, int propSlot, uint argb, bool isNull = false)
    {
        if (handle == 0 || !IsAvailable) return;
        if (FerroSharedRing.ActiveBatchRing is { } ring)
            ring.EnqueueSetSolidBrush(handle, propSlot, argb, isNull);
        else
        {
            FerroSharedRing.FlushIfPending();
            Api->SetSolidBrush(handle, propSlot, argb, isNull ? (byte)1 : (byte)0);
        }
    }

    public static void SetLinearGradient(
        ulong handle,
        int propSlot,
        double sx, double sy, bool startAbs,
        double ex, double ey, bool endAbs,
        int spreadMethod,
        ReadOnlySpan<double> offsets,
        ReadOnlySpan<uint> argbColors)
    {
        if (handle == 0 || !IsAvailable) return;
        FerroSharedRing.FlushIfPending();
        int count = Math.Min(offsets.Length, argbColors.Length);
        fixed (double* oPtr = offsets)
        fixed (uint* cPtr = argbColors)
        {
            Api->SetLinearGradient(
                handle, propSlot,
                sx, sy, startAbs ? (byte)1 : (byte)0,
                ex, ey, endAbs ? (byte)1 : (byte)0,
                spreadMethod, oPtr, cPtr, count);
        }
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void SetThickness(ulong handle, int propSlot, double l, double t, double r, double b)
    {
        if (handle == 0 || !IsAvailable) return;
        if (FerroSharedRing.ActiveBatchRing is { } ring)
            ring.EnqueueSetThickness(handle, propSlot, l, t, r, b);
        else
        {
            FerroSharedRing.FlushIfPending();
            Api->SetThickness(handle, propSlot, l, t, r, b);
        }
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void SetCornerRadius(ulong handle, double tl, double tr, double br, double bl)
    {
        if (handle == 0 || !IsAvailable) return;
        if (FerroSharedRing.ActiveBatchRing is { } ring)
            ring.EnqueueSetCornerRadius(handle, tl, tr, br, bl);
        else
        {
            FerroSharedRing.FlushIfPending();
            Api->SetCornerRadius(handle, tl, tr, br, bl);
        }
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void SetBoxShadow(ulong handle, double ox, double oy, double blur, double spread, uint argb, bool isInset)
    {
        if (handle != 0 && IsAvailable)
        {
            FerroSharedRing.FlushIfPending();
            Api->SetBoxShadow(handle, ox, oy, blur, spread, argb, isInset ? (byte)1 : (byte)0);
        }
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void SetTransform(ulong handle, double tx, double ty, double angleDeg, double sx, double sy)
    {
        if (handle == 0 || !IsAvailable) return;
        if (FerroSharedRing.ActiveBatchRing is { } ring)
            ring.EnqueueSetTransform(handle, tx, ty, angleDeg, sx, sy);
        else
        {
            FerroSharedRing.FlushIfPending();
            Api->SetTransform(handle, tx, ty, angleDeg, sx, sy);
        }
    }

    private static int GridSetDefsCore(byte* ptr, int len, (ulong Handle, byte Rows) s)
        => Api->GridSetDefs(s.Handle, s.Rows, ptr, len);

    public static void GridSetDefs(ulong handle, bool isRows, string spec)
    {
        if (handle == 0 || string.IsNullOrEmpty(spec) || !IsAvailable) return;
        FerroSharedRing.FlushIfPending();
        WithUtf8(spec, (handle, isRows ? (byte)1 : (byte)0), &GridSetDefsCore);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void GridSetCell(ulong child, int row, int col, int rowSpan = -1, int colSpan = -1)
    {
        if (child == 0 || !IsAvailable) return;
        if (FerroSharedRing.ActiveBatchRing is { } ring)
            ring.EnqueueGridSetCell(child, row, col, rowSpan, colSpan);
        else
        {
            FerroSharedRing.FlushIfPending();
            Api->GridSetCell(child, row, col, rowSpan, colSpan);
        }
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void CanvasSetPos(ulong child, double left, double top)
    {
        if (child == 0 || !IsAvailable) return;
        if (FerroSharedRing.ActiveBatchRing is { } ring)
            ring.EnqueueCanvasSetPos(child, left, top);
        else
        {
            FerroSharedRing.FlushIfPending();
            Api->CanvasSetPos(child, left, top);
        }
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void PanelInsertChild(ulong parent, int index, ulong child)
    {
        if (parent == 0 || child == 0 || !IsAvailable) return;
        if (FerroSharedRing.ActiveBatchRing is { } ring)
            ring.EnqueuePanelInsertChild(parent, index, child);
        else
        {
            FerroSharedRing.FlushIfPending();
            Api->PanelInsertChild(parent, index, child);
        }
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void PanelMoveChild(ulong parent, int oldIndex, int newIndex)
    {
        if (parent == 0 || !IsAvailable) return;
        if (FerroSharedRing.ActiveBatchRing is { } ring)
            ring.EnqueuePanelMoveChild(parent, oldIndex, newIndex);
        else
        {
            FerroSharedRing.FlushIfPending();
            Api->PanelMoveChild(parent, oldIndex, newIndex);
        }
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void PanelClear(ulong parent)
    {
        if (parent == 0 || !IsAvailable) return;
        if (FerroSharedRing.ActiveBatchRing is { } ring)
            ring.EnqueuePanelClear(parent);
        else
        {
            FerroSharedRing.FlushIfPending();
            Api->PanelClear(parent);
        }
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void SetTextTrimming(ulong handle, int mode)
    {
        if (handle != 0 && IsAvailable)
        {
            FerroSharedRing.FlushIfPending();
            Api->SetTextTrimming(handle, mode);
        }
    }

    public static ulong BitmapCreateRgba(int width, int height, int stride, ReadOnlySpan<byte> rgba, bool isOpaque)
    {
        if (width <= 0 || height <= 0 || rgba.IsEmpty || !IsAvailable) return 0;
        fixed (byte* ptr = rgba)
        {
            return Api->BitmapCreateRgba(width, height, stride, ptr, rgba.Length, isOpaque ? (byte)1 : (byte)0);
        }
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void BitmapRelease(ulong bitmapId)
    {
        if (bitmapId != 0 && IsAvailable)
            Api->BitmapRelease(bitmapId);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void ImageSetBitmap(ulong imageHandle, ulong bitmapId)
    {
        if (imageHandle != 0 && IsAvailable)
        {
            FerroSharedRing.FlushIfPending();
            Api->ImageSetBitmap(imageHandle, bitmapId);
        }
    }

    public static void TextBlockSetInlines(ulong tbHandle, ReadOnlySpan<ulong> runHandles)
    {
        if (tbHandle == 0 || !IsAvailable) return;
        FerroSharedRing.FlushIfPending();
        if (runHandles.IsEmpty)
        {
            Api->TextBlockSetInlines(tbHandle, null, 0);
            return;
        }
        fixed (ulong* ptr = runHandles)
        {
            Api->TextBlockSetInlines(tbHandle, ptr, runHandles.Length);
        }
    }

    private static int PathSetDataCore(byte* ptr, int len, (ulong Handle, int Cap) s)
        => Api->PathSetData(s.Handle, ptr, len, s.Cap);

    public static void PathSetData(ulong pathHandle, string svgData, int strokeLineCap = -1)
    {
        if (pathHandle == 0 || string.IsNullOrEmpty(svgData) || !IsAvailable) return;
        FerroSharedRing.FlushIfPending();
        WithUtf8(svgData, (pathHandle, strokeLineCap), &PathSetDataCore);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void ScrollSetOffset(ulong scroller, double x, double y)
    {
        if (scroller == 0 || !IsAvailable) return;
        if (FerroSharedRing.ActiveBatchRing is { } ring)
            ring.EnqueueSetScrollOffset(scroller, x, y);
        else
        {
            FerroSharedRing.FlushIfPending();
            Api->ScrollSetOffset(scroller, x, y);
        }
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void ScrollToEnd(ulong scroller)
    {
        if (scroller != 0 && IsAvailable)
        {
            FerroSharedRing.FlushIfPending();
            Api->ScrollToEnd(scroller);
        }
    }

    public static void ScrollOnChanged(ulong scroller, Action<double, double, double, double, double, double> callback)
    {
        if (scroller == 0 || callback is null || !IsAvailable) return;
        var token = Interlocked.Increment(ref s_nextScrollToken);
        if (callback.Target is { } target)
        {
            var list = s_scrollAnchors.GetOrCreateValue(target);
            lock (list) { list.Add(callback); }
            s_scrollCallbacks[token] = new WeakReference<Action<double, double, double, double, double, double>>(callback);
        }
        else
        {
            s_scrollCallbacks[token] = callback;
        }
        if (s_scrollTokenByHandle.TryGetValue(scroller, out var oldTok))
            s_scrollCallbacks.TryRemove(oldTok, out _);
        s_scrollTokenByHandle[scroller] = token;
        var st = Api->ScrollOnChanged(
            scroller,
            (void*)(delegate* unmanaged[Cdecl]<long, double, double, double, double, double, double, void>)&OnScrollChangedTrampoline,
            token);
        if (st != FerroOk)
        {
            s_scrollCallbacks.TryRemove(token, out _);
            s_scrollTokenByHandle.TryRemove(scroller, out _);
        }
    }

    // --- Drawing helpers ---

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void DrawRect(long ctx, double x, double y, double w, double h, double rx, double ry, uint fillArgb, uint strokeArgb, double thickness)
    {
        var api = Api;
        if (ctx < 0)
        {
            api->CtxDrawRect(ctx, x, y, w, h, rx, ry, fillArgb, strokeArgb, thickness);
            return;
        }
        long brush = fillArgb != 0 ? api->DrawBrush(fillArgb) : 0;
        long pen = strokeArgb != 0 && thickness > 0 ? api->DrawPen(strokeArgb, thickness) : 0;
        api->DrawRect(ctx, x, y, w, h, rx, ry, brush, pen);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void DrawEllipse(long ctx, double cx, double cy, double rx, double ry, uint fillArgb, uint strokeArgb, double thickness)
    {
        var api = Api;
        if (ctx < 0)
        {
            api->CtxDrawEllipse(ctx, cx, cy, rx, ry, fillArgb, strokeArgb, thickness);
            return;
        }
        // Core C API `ferro_draw_ellipse` expects bounding rect (x, y, width, height).
        long brush = fillArgb != 0 ? api->DrawBrush(fillArgb) : 0;
        long pen = strokeArgb != 0 && thickness > 0 ? api->DrawPen(strokeArgb, thickness) : 0;
        api->DrawEllipse(ctx, cx - rx, cy - ry, rx * 2.0, ry * 2.0, brush, pen);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void DrawLine(long ctx, double x1, double y1, double x2, double y2, uint strokeArgb, double thickness)
    {
        var api = Api;
        if (ctx < 0)
        {
            api->CtxDrawLine(ctx, x1, y1, x2, y2, strokeArgb, thickness);
            return;
        }
        long pen = strokeArgb != 0 && thickness > 0 ? api->DrawPen(strokeArgb, thickness) : 0;
        api->DrawLine(ctx, x1, y1, x2, y2, pen);
    }

    private static int CtxDrawPathCore(byte* ptr, int len, (long Ctx, uint Fill, uint Stroke, double Thickness) s)
        => Api->CtxDrawPath(s.Ctx, ptr, len, s.Fill, s.Stroke, s.Thickness);
    private static int DrawPathCore(byte* ptr, int len, (long Ctx, long Brush, long Pen) s)
        => Api->DrawPath(s.Ctx, ptr, len, s.Brush, s.Pen);

    public static void DrawPath(long ctx, string pathData, uint fillArgb, uint strokeArgb, double thickness)
    {
        if (string.IsNullOrEmpty(pathData)) return;
        var api = Api;
        if (ctx < 0)
        {
            WithUtf8(pathData, (ctx, fillArgb, strokeArgb, thickness), &CtxDrawPathCore);
            return;
        }
        long brush = fillArgb != 0 ? api->DrawBrush(fillArgb) : 0;
        long pen = strokeArgb != 0 && thickness > 0 ? api->DrawPen(strokeArgb, thickness) : 0;
        WithUtf8(pathData, (ctx, brush, pen), &DrawPathCore);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void DrawPathUtf8(long ctx, ReadOnlySpan<byte> utf8Path, uint fillArgb, uint strokeArgb, double thickness)
    {
        if (utf8Path.IsEmpty) return;
        var api = Api;
        if (ctx < 0)
        {
            fixed (byte* ptr = utf8Path)
            {
                api->CtxDrawPath(ctx, ptr, utf8Path.Length, fillArgb, strokeArgb, thickness);
            }
            return;
        }
        long brush = fillArgb != 0 ? api->DrawBrush(fillArgb) : 0;
        long pen = strokeArgb != 0 && thickness > 0 ? api->DrawPen(strokeArgb, thickness) : 0;
        fixed (byte* ptr = utf8Path)
        {
            api->DrawPath(ctx, ptr, utf8Path.Length, brush, pen);
        }
    }

    /// <summary>Fills the next rectangle, ellipse or path of a control that draws itself with a linear gradient.
    /// Returns false where the native side takes colors only.</summary>
    public static bool FillLinearGradient(
        long ctx, ReadOnlySpan<double> points, bool startAbsolute, bool endAbsolute, int spread, double opacity,
        ReadOnlySpan<double> offsets, ReadOnlySpan<uint> colors)
    {
        if (ctx >= 0 || !HasV4 || offsets.IsEmpty) return false;
        fixed (double* p = points)
        fixed (double* o = offsets)
        fixed (uint* c = colors)
        {
            return Api->CtxFillLinearGradient(
                ctx, p, startAbsolute ? (byte)1 : (byte)0, endAbsolute ? (byte)1 : (byte)0, spread, opacity, o, c, offsets.Length) == FerroOk;
        }
    }

    private static int CtxDrawTextCore(byte* ptr, int len, (long Ctx, double X, double Y, double FontSize, uint Color) s)
        => Api->CtxDrawText(s.Ctx, ptr, len, s.X, s.Y, s.FontSize, s.Color);
    private static int DrawTextCore(byte* ptr, int len, (long Ctx, double X, double Y, double FontSize, long Brush) s)
        => Api->DrawText(s.Ctx, ptr, len, s.X, s.Y, s.FontSize, s.Brush);

    public static void DrawText(long ctx, string text, double x, double y, double fontSize, uint colorArgb)
    {
        if (string.IsNullOrEmpty(text)) return;
        var api = Api;
        if (ctx < 0)
        {
            WithUtf8(text, (ctx, x, y, fontSize, colorArgb), &CtxDrawTextCore);
            return;
        }
        long brush = colorArgb != 0 ? api->DrawBrush(colorArgb) : 0;
        WithUtf8(text, (ctx, x, y, fontSize, brush), &DrawTextCore);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void DrawPushClip(long ctx, double x, double y, double w, double h)
    {
        var api = Api;
        if (ctx < 0)
            api->CtxPushClip(ctx, x, y, w, h);
        else
            api->DrawPushClip(ctx, x, y, w, h);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void DrawPushTransform(long ctx, double m11, double m12, double m21, double m22, double dx, double dy)
    {
        var api = Api;
        if (ctx < 0)
            api->CtxPushTransform(ctx, m11, m12, m21, m22, dx, dy);
        else
            api->DrawPushTransform(ctx, m11, m12, m21, m22, dx, dy);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void DrawPushOpacity(long ctx, double opacity)
    {
        var api = Api;
        if (ctx < 0)
            api->CtxPushOpacity(ctx, opacity);
        else
            api->DrawPushOpacity(ctx, opacity);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void DrawPop(long ctx)
    {
        var api = Api;
        if (ctx < 0)
            api->CtxPop(ctx);
        else
            api->DrawPop(ctx);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static int ElementMeasure(ulong handle, double availableWidth, double availableHeight)
    {
        if (handle == 0 || !IsAvailable) return FerroOk;
        FerroSharedRing.FlushIfPending();
        return Api->ElementMeasure(handle, availableWidth, availableHeight);
    }

    /// <summary>Runs the pending native layout of the root an element is in.</summary>
    public static void ElementUpdateLayout(ulong handle)
    {
        if (handle == 0 || !HasV4) return;
        FerroSharedRing.FlushIfPending();
        Check(Api->ElementUpdateLayout(handle));
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static int ElementArrange(ulong handle, double x, double y, double width, double height)
    {
        if (handle == 0 || !IsAvailable) return FerroOk;
        FerroSharedRing.FlushIfPending();
        return Api->ElementArrange(handle, x, y, width, height);
    }
}
