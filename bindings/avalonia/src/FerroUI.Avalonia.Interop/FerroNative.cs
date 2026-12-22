using System.Buffers;
using System.IO;
using System.Reflection;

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
}

/// <summary>
/// Primary native bridge loader and fast-path entry point for `libferroui_avalonia`.
/// </summary>
public static unsafe partial class FerroNative
{
    public const string LibraryName = "ferroui_avalonia";
    public const int FerroOk = 0;
    private const int Panicked = -15;
    public const int FerroBufferTooSmall = -14;
    /// <summary>A handler of .NET threw below a write (<c>FERRO_AVALONIA_THROWN</c>).</summary>
    private const int Thrown = -100;

    private static readonly Lock s_loadLock = new();
    private static nint _apiPtr;
    private static volatile bool _attemptedLoad;
    private static string? _loadedLibraryPath;
    [ThreadStatic]
    private static byte t_isUiThread;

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

    /// <summary>What FerroUI calls once: it is kept until then by the handle that is its number.</summary>
    private static T Taken<T>(long number) where T : class
    {
        var kept = GCHandle.FromIntPtr((nint)number);
        var called = (T)kept.Target!;
        kept.Free();
        return called;
    }

    private static long Kept(Delegate called) => GCHandle.ToIntPtr(GCHandle.Alloc(called));

    /// <summary>FerroUI has not taken what it was to call: it never calls it.</summary>
    private static void Drop(int status, long kept) { if (status != FerroOk) GCHandle.FromIntPtr((nint)kept).Free(); }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    private static void OnFrame(long number, long ticks)
    {
        var callback = Taken<Action<TimeSpan>>(number);
        try
        {
            FerroSharedRing.FlushIfPending();
            FerroHandleRegistry.DrainPendingReleases();
            callback(TimeSpan.FromTicks(ticks));
        }
        catch (Exception ex) { Console.Error.WriteLine($"FerroUI.Avalonia animation frame error: {ex}"); }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    private static long OnPost(long number)
    {
        var callback = Taken<Action>(number);
        try { callback(); }
        catch (Exception ex)
        {
            if (PostFailed is { } failed) failed(ex);
            else Console.Error.WriteLine($"FerroUI.Avalonia post callback error: {ex}");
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

    /// <summary>The version of the table this assembly is written for (<c>FERRO_AVALONIA_API_TABLE_VERSION</c>).</summary>
    private const uint ApiTableVersion = 16;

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
                if (table != null && table->Version == ApiTableVersion && table->StructSize == (uint)sizeof(FerroAvaloniaApiTableNative))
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

    public static void EnsureLoaded()
    {
        if (!TryEnsureLoaded())
        {
            var rid = CurrentPortableRid;
            throw new DllNotFoundException(
                $"Failed to load native FerroUI library '{LibraryName}' for RID '{rid}'. " +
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
        FerroElementBridge.Register();
        Start();
    }

    private static Action? s_started;
    private static bool s_hasStarted;

    /// <summary>FerroUI has its thread, this one, or a platform for it.</summary>
    internal static void Start()
    {
        s_hasStarted = true;
        s_started?.Invoke();
    }

    /// <summary>Calls the action when FerroUI gets its thread or a platform, and now when it has them.</summary>
    public static void WhenStarted(Action action)
    {
        s_started = action;
        if (s_hasStarted && IsUiThread) action();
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
        if (status == Thrown) { FerroElementBridge.ThrowPending(); return; }
        var ptr = Volatile.Read(ref _apiPtr);
        var msg = ptr != 0 ? Marshal.PtrToStringUTF8((IntPtr)((FerroAvaloniaApiTableNative*)ptr)->LastError()) : null;
        // FerroUI refuses what an object cannot do now with a panic.
        const string Refused = "the framework panicked: ";
        if (status == Panicked && msg?.StartsWith(Refused, StringComparison.Ordinal) == true) throw new InvalidOperationException(msg[Refused.Length..]);
        throw new FerroInteropException(status, $"{msg ?? "FerroUI C ABI error"} [status {status}]");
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

    public static void RequestAnimationFrame(ulong topLevelHandle, Action<TimeSpan> callback)
    {
        if (topLevelHandle == 0 || callback is null || !IsAvailable) return;
        long kept = Kept(callback);
        Drop(Api->RequestAnimationFrame(topLevelHandle, (void*)(delegate* unmanaged[Cdecl]<long, long, void>)&OnFrame, kept), kept);
    }

    /// <summary>What becomes of an exception of a posted callback: the dispatcher throws it as one of a job.</summary>
    public static Action<Exception>? PostFailed { get; set; }

    public static void PostToUiThread(Action callback)
    {
        if (callback is null || !IsAvailable) return;
        long kept = Kept(callback);
        Drop(Api->Post((void*)(delegate* unmanaged[Cdecl]<long, long>)&OnPost, kept), kept);
    }

}
