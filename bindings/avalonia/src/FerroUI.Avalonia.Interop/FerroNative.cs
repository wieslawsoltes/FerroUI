using System.IO;
using System.Reflection;
using FerroAbi = FerroUI.Abi.FerroUI_Avalonia_Interop.FerroAbi;

namespace FerroUI.Avalonia.Interop;

/// <summary>A call of FerroUI failed, with its status (<see cref="FerroStatus"/>).</summary>
public sealed class FerroInteropException(int status, string message) : Exception(message)
{
    public int Status { get; } = status;
}

/// <summary>The library of FerroUI: where it is, the thread it has, and what its calls answer.</summary>
public static unsafe partial class FerroNative
{
    /// <summary>The switch that is on in a program the library is linked into (<c>FerroUI.Avalonia.Deploy.targets</c>).</summary>
    public const string LinkedSwitch = "FerroUI.Avalonia.IsLinked";

    /// <summary>Whether the library is linked into the program.</summary>
    [System.Diagnostics.CodeAnalysis.FeatureSwitchDefinition(LinkedSwitch)]
    public static bool IsLinked => FerroAbi.IsLinked;

    /// <summary>The functions of the library, from its first use on. Null: there is none this assembly was made for.</summary>
    private static class Library
    {
        public static readonly FerroAvaloniaApiTableNative* Table = Load();
        public static string? OtherBuild;

        private static FerroAvaloniaApiTableNative* Load()
        {
            // The members of the table call the functions themselves then: there is none to point at.
            if (FerroAbi.IsLinked)
            {
                if (!FerroImports.Linked(FerroAvaloniaApiTableNative.Expected, FerroIds.Fingerprint, FerroAbi.Fingerprint)) return Other();
                FerroClassMap.Enter();
                return (FerroAvaloniaApiTableNative*)1;
            }
            FerroAvaloniaApiTableNative* table;
            try { table = FerroImports.ApiTable(); }
            // What only reads the assembly has no library.
            catch (Exception) { return null; }
            // The numbers of the types, properties and events are of one build: with another one, values go to other properties without any error.
            if (table->Version != FerroAvaloniaApiTableNative.Expected || table->StructSize != sizeof(FerroAvaloniaApiTableNative) || table->ApiFingerprint() != FerroIds.Fingerprint) return Other();
            // SkiaSharp draws with the Skia of this library, and asks for it at its first call. Linked in, it calls the function itself.
            AppContext.SetData("FerroUI.SkiaApiTable", (nint)table->SkiaApiTable());
            return table;
        }

        private static FerroAvaloniaApiTableNative* Other()
        {
            OtherBuild = $"The native library '{LibraryName}' and the managed assemblies are of different builds of FerroUI. Use packages of the same version.";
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
        if (!TryEnsureLoaded()) throw new DllNotFoundException($"There is no library '{LibraryName}' of FerroUI for {RuntimeInformation.RuntimeIdentifier}. Install the NuGet package '{Package}.{RuntimeInformation.RuntimeIdentifier}' or '{Package}', or set {Variable} to the path of the library.");
    }

    private static nint s_library;

#pragma warning disable CA2255 // the first call of the library may be anywhere
    // The runtime asks for each function anew: all are of the library that was found first.
    [ModuleInitializer]
    internal static void Resolve()
    {
        if (!FerroAbi.IsLinked) NativeLibrary.SetDllImportResolver(typeof(FerroNative).Assembly, static (name, assembly, search) =>
        {
            if (name != LibraryName) return 0;
            if (s_library == 0 && s_ahead?.IsAlive == true)
            {
                Interlocked.Exchange(ref s_meanwhile, null)?.Invoke();
                s_ahead.Join();
            }
            return s_library != 0 ? s_library : s_library = Find(assembly, search);
        });
    }
#pragma warning restore CA2255

    private static Thread? s_ahead;
    private static Action? s_meanwhile;

    /// <summary>An application begins, which needs the library: a thread of its own loads it, and this one goes on. Where this one needs it first, it does
    /// <paramref name="meanwhile"/> before it waits, which is something every application does and which calls nothing of the library.</summary>
    public static void LoadAhead(Action meanwhile)
    {
        if (FerroAbi.IsLinked || OperatingSystem.IsBrowser() || s_library != 0 || Interlocked.CompareExchange(ref s_meanwhile, meanwhile, null) != null || s_ahead != null) return;
        s_ahead = new Thread(static () =>
        {
            try { s_library = Find(typeof(FerroNative).Assembly, null); }
            // Whoever needs the library looks for it again, and is told.
            catch (Exception) { }
        }) { IsBackground = true };
        s_ahead.Start();
    }

    /// <summary>The library that is given, that of the application, or that of a build of FerroUI the application is in.</summary>
    private static nint Find(Assembly assembly, DllImportSearchPath? search)
    {
        string application = AppContext.BaseDirectory, file = OperatingSystem.IsWindows() ? $"{LibraryName}.dll" : OperatingSystem.IsMacOS() ? $"lib{LibraryName}.dylib" : $"lib{LibraryName}.so";
        nint library = Given is { Length: > 0 } given ? First([Path.GetFullPath(given)], assembly, search) : 0;
        if (library == 0) library = First(Places(application, file), assembly, search);
        for (var folder = library == 0 ? new DirectoryInfo(application) : null; library == 0 && folder != null; folder = folder.Parent) library = First(Builds(folder.FullName, file), assembly, search);
        return library;
    }

    /// <summary>The library in the first of the places that has one. It is the first thing a program does, so nothing else is loaded for it.</summary>
    private static nint First(string[] places, Assembly assembly, DllImportSearchPath? search)
    {
        foreach (string name in places)
        {
            bool isPath = name.Contains('/');
            string place = isPath ? Path.GetFullPath(name) : name;
            if (place == Program ? !IsProgram(out nint library) : isPath && !File.Exists(place) || !NativeLibrary.TryLoad(place, assembly, search, out library)) continue;
            LoadedLibraryPath = place;
            return library;
        }
        return 0;
    }

    /// <summary>Whether FerroUI is in the program itself, as on iOS and in a browser.</summary>
    private static bool IsProgram(out nint program)
    {
        program = 0;
        try { program = NativeLibrary.GetMainProgramHandle(); }
        catch (PlatformNotSupportedException) { }
        return program != 0 && NativeLibrary.TryGetExport(program, ProgramHas, out _);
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

    /// <summary>FerroUI has its thread, this one, or a platform for it.</summary>
    internal static void Start() => s_started?.Invoke();

    /// <summary>Calls the action when FerroUI gets its thread or a platform, and now when it has them.</summary>
    public static void WhenStarted(Action action)
    {
        s_started = action;
        if (t_isReady) action();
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
    public static Exception? Failure(int status)
    {
        if (status == (int)FerroStatus.Thrown)
        {
            FerroElementBridge.ThrowPending();
            return null;
        }
        return Failure(status, Marshal.PtrToStringUTF8((nint)Api->ErrorText(status)));
    }

    /// <summary>What a status is with the text that came with it.</summary>
    public static Exception Failure(int status, string? message)
    {
        // FerroUI refuses what an object cannot do now with a panic.
        const string Refused = "the framework panicked: ";
        if (status == (int)FerroStatus.Panic && message?.StartsWith(Refused, StringComparison.Ordinal) == true) (status, message) = ((int)FerroStatus.InvalidState, message[Refused.Length..]);
        return (FerroStatus)status switch
        {
            FerroStatus.InvalidState => new InvalidOperationException(message),
            FerroStatus.InvalidArgument when FerroImports.ErrorIsRange() || message?.EndsWith("is out of range", StringComparison.Ordinal) == true => new ArgumentOutOfRangeException(null, message),
            FerroStatus.InvalidArgument => new ArgumentException(message),
            FerroStatus.NotSupported => new NotSupportedException(message),
            FerroStatus.Io => new System.IO.IOException(message),
            FerroStatus.AccessDenied => new UnauthorizedAccessException(message),
            FerroStatus.BadHandle => new ObjectDisposedException(null, message),
            _ => new FerroInteropException(status, $"{message ?? "FerroUI C ABI error"} [status {status}]"),
        };
    }

    /// <summary>Calls back with the time of the next frame of a window.</summary>
    public static void RequestAnimationFrame(ulong topLevel, Action<TimeSpan> callback)
    {
        FerroChanges.TakeIfPending();
        if (topLevel != 0) CallOnce(topLevel, callback);
    }

    /// <summary>Calls back when the dialog a window is ends, however it does; at once when it did.</summary>
    public static void WhenDialogEnds(ulong window, Action callback) => CallOnce(window, _ => callback(), true);

    public static void PostToUiThread(Action callback) => CallOnce(0, _ => callback());

    /// <summary>Has FerroUI call back once: the handle that keeps the callback until then is its number.</summary>
    private static void CallOnce(ulong topLevel, Action<TimeSpan> callback, bool isEnd = false)
    {
        if (!IsAvailable) return;
        var kept = GCHandle.Alloc(callback);
        if (FerroImports.CallOnce(topLevel, isEnd, &OnTurn, GCHandle.ToIntPtr(kept)) != 0) kept.Free();
    }

    /// <summary>What becomes of an exception below a call nobody of .NET made: the dispatcher throws it as one of a job.</summary>
    public static Action<Exception>? PostFailed { get; set; }

    internal static void Report(Exception e)
    {
        if (PostFailed is { } failed) failed(e);
        else FerroImports.Report(System.Text.Encoding.UTF8.GetBytes(e.ToString()));
    }
}
