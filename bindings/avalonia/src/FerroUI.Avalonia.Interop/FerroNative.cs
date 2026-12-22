using System.IO;
using System.Reflection;

namespace FerroUI.Avalonia.Interop;

/// <summary>A call of FerroUI failed, with its status (<see cref="FerroStatus"/>).</summary>
public sealed class FerroInteropException(int status, string message) : Exception(message)
{
    public int Status { get; } = status;
}

/// <summary>The library of FerroUI: where it is, the thread it has, and what its calls answer.</summary>
public static unsafe partial class FerroNative
{
    public const string LibraryName = "ferroui_avalonia";
    public const int FerroOk = 0;

    /// <summary>The functions of the library, from its first use on. Null: there is none this assembly was made for.</summary>
    private static class Library
    {
        public static readonly FerroAvaloniaApiTableNative* Table = Load();
        public static string? OtherBuild;

        private static FerroAvaloniaApiTableNative* Load()
        {
            try
            {
                var table = FerroImports.ApiTable();
                if (table == null || table->Version != FerroAvaloniaApiTableNative.Expected || table->StructSize != sizeof(FerroAvaloniaApiTableNative)) return null;
                // The numbers of the types, properties and events are of one build: with another one, values go to other properties without any error.
                long fingerprint = table->ApiFingerprint();
                if (fingerprint == FerroIds.Fingerprint) return table;
                OtherBuild = $"The native library '{LibraryName}' and the managed assemblies are of different builds of FerroUI (API fingerprint {fingerprint}, expected {FerroIds.Fingerprint}). Use packages of the same version.";
            }
            catch (Exception)
            {
                // What only reads the assembly has no library.
            }
            return null;
        }
    }

    public static string? LoadedLibraryPath { get; private set; }

    public static bool IsAvailable => Library.Table != null || TryEnsureLoaded();

    public static FerroAvaloniaApiTableNative* Api
    {
        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        get
        {
            if (Library.Table == null) EnsureLoaded();
            return Library.Table;
        }
    }

    public static bool TryEnsureLoaded() => Library.Table != null || (Library.OtherBuild is { } failure ? throw new InvalidOperationException(failure) : false);

    public static void EnsureLoaded()
    {
        if (TryEnsureLoaded()) return;
        var rid = RuntimeInformation.RuntimeIdentifier;
        throw new DllNotFoundException(
            $"Failed to load native FerroUI library '{LibraryName}' for RID '{rid}'. Install NuGet package 'FerroUI.Avalonia.Native.{rid}' (or umbrella 'FerroUI.Avalonia.Native') or set FERROUI_AVALONIA_LIBRARY to the native binary path.");
    }

    private const string InProgram = "__Internal";
    private static nint s_library;

#pragma warning disable CA2255 // the first call of the library may be anywhere
    // The runtime asks for each function anew: all are of the library that was found first.
    [ModuleInitializer]
    internal static void Resolve() => NativeLibrary.SetDllImportResolver(typeof(FerroNative).Assembly, static (name, assembly, search) => name != LibraryName ? 0 : s_library != 0 ? s_library : s_library = Find(assembly, search));
#pragma warning restore CA2255

    private static nint Find(Assembly assembly, DllImportSearchPath? search)
    {
        foreach (var place in Places())
        {
            nint library = 0;
            if (place == InProgram ? !IsInProgram(out library) : Path.IsPathRooted(place) ? !File.Exists(place) || !NativeLibrary.TryLoad(place, out library) : !NativeLibrary.TryLoad(place, assembly, search, out library)) continue;
            LoadedLibraryPath = place;
            return library;
        }
        return 0;
    }

    private static bool IsInProgram(out nint library)
    {
        library = 0;
        try { library = NativeLibrary.GetMainProgramHandle(); }
        catch (PlatformNotSupportedException) { }
        return library != 0 && NativeLibrary.TryGetExport(library, "ferro_avalonia_api_table", out _);
    }

    /// <summary>Where the library may be, the first place first: the one that is given, the application itself, as on iOS and in a browser, its
    /// folders, and where the platform looks for a name.</summary>
    private static IEnumerable<string> Places()
    {
        var file = OperatingSystem.IsWindows() ? $"{LibraryName}.dll" : OperatingSystem.IsMacOS() ? $"lib{LibraryName}.dylib" : $"lib{LibraryName}.so";
        if ((Environment.GetEnvironmentVariable("FERROUI_AVALONIA_LIBRARY") ?? Environment.GetEnvironmentVariable("FERROUI_LIBRARY")) is { Length: > 0 } given) yield return Path.GetFullPath(given);
        yield return InProgram;
        var application = AppContext.BaseDirectory;
        foreach (var folder in (string[])[application, Environment.CurrentDirectory])
        {
            yield return Path.Combine(folder, file);
            yield return Path.Combine(folder, "runtimes", RuntimeInformation.RuntimeIdentifier, "native", file);
        }
        if (OperatingSystem.IsMacOS()) yield return Path.GetFullPath(Path.Combine(application, "..", "Frameworks", file));
        yield return file;
        yield return LibraryName;
        // The application may be in the folder of a build of FerroUI.
        for (var folder = new DirectoryInfo(application); folder != null; folder = folder.Parent)
            foreach (var profile in (string[])["release-unwind", "release", "dist", "debug"]) yield return Path.Combine(folder.FullName, "target", profile, file);
    }

    [ThreadStatic] private static bool t_isUiThread, t_isReady;

    public static bool IsUiThread
    {
        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        get => t_isUiThread || IsAvailable && (t_isUiThread = Library.Table->IsUiThread() != 0);
    }

    /// <summary>Gives FerroUI this thread, unless it has it, and what it calls of .NET.</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void EnsureUiInitialized()
    {
        if (!t_isReady) MakeReady();
    }

    private static void MakeReady()
    {
        if (!IsAvailable) return;
        if (!IsUiThread) Check(Library.Table->Init());
        t_isUiThread = t_isReady = true;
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
        if (status != 0) Throw(status);
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    private static void Throw(int status)
    {
        if (Failure(status) is { } failure) throw failure;
    }

    /// <summary>What a status other than 0 is in .NET. What a handler of .NET threw below the call is thrown here.</summary>
    internal static Exception? Failure(int status)
    {
        if (status == (int)FerroStatus.Thrown)
        {
            FerroElementBridge.ThrowPending();
            return null;
        }
        var message = Marshal.PtrToStringUTF8((nint)Api->LastError());
        // FerroUI refuses what an object cannot do now with a panic.
        const string Refused = "the framework panicked: ";
        return status == (int)FerroStatus.Panic && message?.StartsWith(Refused, StringComparison.Ordinal) == true
            ? new InvalidOperationException(message[Refused.Length..])
            : new FerroInteropException(status, $"{message ?? "FerroUI C ABI error"} [status {status}]");
    }

    // What FerroUI calls once is kept until then by the handle that is its number.
    private static long Kept(Delegate called) => GCHandle.ToIntPtr(GCHandle.Alloc(called));

    private static T Taken<T>(long number) where T : class
    {
        var kept = GCHandle.FromIntPtr((nint)number);
        var called = (T)kept.Target!;
        kept.Free();
        return called;
    }

    public static void RequestAnimationFrame(ulong topLevel, Action<TimeSpan> callback)
    {
        if (topLevel == 0 || !IsAvailable) return;
        long kept = Kept(callback);
        if (Api->RequestAnimationFrame(topLevel, (void*)(delegate* unmanaged[Cdecl]<long, long, void>)&OnFrame, kept) != 0) Taken<Delegate>(kept);
    }

    private static void Frame(long number, long ticks)
    {
        var callback = Taken<Action<TimeSpan>>(number);
        FerroChanges.TakeIfPending();
        FerroHandleRegistry.DrainPendingReleases();
        callback(TimeSpan.FromTicks(ticks));
    }

    public static void PostToUiThread(Action callback)
    {
        if (!IsAvailable) return;
        long kept = Kept(callback);
        if (Api->Post((void*)(delegate* unmanaged[Cdecl]<long, long>)&OnPost, kept) != 0) Taken<Delegate>(kept);
    }

    private static void Posted(long number) => Taken<Action>(number)();

    /// <summary>What becomes of an exception of a posted callback: the dispatcher throws it as one of a job.</summary>
    public static Action<Exception>? PostFailed { get; set; }

    private static void PostedFailed(Exception e)
    {
        if (PostFailed is { } failed) failed(e);
        else Console.Error.WriteLine($"FerroUI.Avalonia post callback error: {e}");
    }
}
