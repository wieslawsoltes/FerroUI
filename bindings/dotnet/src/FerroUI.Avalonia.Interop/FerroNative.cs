using System.IO;
using System.Reflection;
using FerroAbi = FerroUI.Abi.FerroUI_Avalonia_Interop.FerroAbi;

namespace FerroUI.Avalonia.Interop;

/// <summary>A call of FerroUI failed, with its status (<see cref="FerroStatus"/>).</summary>
public sealed class FerroInteropException(int status, string? message) : Exception($"{message} [status {status}]") { public int Status { get; } = status; }

/// <summary>The library of FerroUI: where it is, the thread it has, and what its calls answer.</summary>
public static unsafe partial class FerroNative
{
    /// <summary>The switch that is on in a program the library is linked into (<c>FerroUI.DotNet.Deploy.targets</c>).</summary>
    public const string LinkedSwitch = "FerroUI.Avalonia.IsLinked";

    /// <summary>Whether the library is linked into the program.</summary>
    [System.Diagnostics.CodeAnalysis.FeatureSwitchDefinition(LinkedSwitch)]
    public static bool IsLinked => FerroAbi.IsLinked;

    /// <summary>The functions of the library, from its first use on. Null: there is none this assembly was made for.</summary>
    private static class Library
    {
        public static readonly FerroAvaloniaApiTableNative* Table = Load();
        public static bool IsOther;

        private static FerroAvaloniaApiTableNative* Load()
        {
            // The members of the table call the functions themselves then: there is none to point at.
            if (FerroAbi.IsLinked)
            {
                if (IsOther = !FerroImports.Linked(FerroAvaloniaApiTableNative.Expected, FerroIds.Fingerprint, FerroAbi.Fingerprint)) return null;
                FerroClassMap.Enter();
                return (FerroAvaloniaApiTableNative*)1;
            }
            FerroAvaloniaApiTableNative* table;
            try { table = FerroImports.ApiTable(); }
            // What only reads the assembly has no library.
            catch (Exception) { return null; }
            // The numbers of the types, properties and events, and the places of the functions, are of one build: with another one, values go to other properties and calls to other functions.
            if (IsOther = table->Version != FerroAvaloniaApiTableNative.Expected || table->StructSize != sizeof(FerroAvaloniaApiTableNative) || table->ApiFingerprint() != FerroIds.Fingerprint || FerroImports.Bound(FerroAbi.Fingerprint) == null) return null;
            // SkiaSharp draws with the Skia of this library, and asks for it at its first call. Linked in, it calls the function itself.
            AppContext.SetData("FerroUI.SkiaApiTable", (nint)table->SkiaApiTable());
            return table;
        }
    }

    /// <summary>What to say where the library is not the one an assembly was generated for: the version and the number of each.</summary>
    internal static string OtherThan(ulong expected)
    {
        ulong number;
        string found = "an older version";
        try { found = $"{Marshal.PtrToStringUTF8((nint)FerroImports.Build(&number))} ({number:x16})"; } catch (EntryPointNotFoundException) { }
        return $"The native library '{LibraryName}' is of FerroUI.DotNet {found}, and the managed assemblies are of {FerroBound.Version} ({expected:x16}). Use packages of the same version.";
    }

    public static string? LoadedLibraryPath { get; private set; }

    public static bool IsAvailable { [MethodImpl(MethodImplOptions.AggressiveInlining)] get => Library.Table != null || IsOther(); }
    private static bool IsOther() => Library.IsOther ? throw new InvalidOperationException(OtherThan(FerroAbi.Fingerprint)) : false;

    public static FerroAvaloniaApiTableNative* Api
    {
        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        get
        {
            if (Library.Table == null) EnsureLoaded();
            return Library.Table;
        }
    }

    public static void EnsureLoaded()
    {
        if (!IsAvailable) throw new DllNotFoundException($"There is no library '{LibraryName}' of FerroUI for {RuntimeInformation.RuntimeIdentifier}. Install the NuGet package '{Package}.{RuntimeInformation.RuntimeIdentifier}' or '{Package}', or set {Variable} to the path of the library.");
    }

    private static nint s_library;

#pragma warning disable CA2255 // the first call of the library may be anywhere
    // The runtime asks for each function anew: all are of the library that was found first.
    [ModuleInitializer]
    internal static void Resolve()
    {
        if (!FerroAbi.IsLinked) NativeLibrary.SetDllImportResolver(typeof(FerroNative).Assembly, Resolved);
    }
#pragma warning restore CA2255

    private static nint Resolved(string name, Assembly assembly, DllImportSearchPath? search)
    {
        if (name != LibraryName) return 0;
        if (s_library == 0 && s_ahead?.IsAlive == true) { Interlocked.Exchange(ref s_meanwhile, null)?.Invoke(); s_ahead.Join(); }
        return s_library != 0 ? s_library : s_library = Find(assembly, search);
    }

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

    public static bool IsUiThread { [MethodImpl(MethodImplOptions.AggressiveInlining)] get => t_isUiThread || AskThread(); }
    /// <summary>Not in who asks: a method with a call of the library in it makes ready for the call each time it runs.</summary>
    [MethodImpl(MethodImplOptions.NoInlining)] private static bool AskThread() => IsAvailable && (t_isUiThread = Library.Table->IsUiThread() != 0);

    /// <summary>Gives FerroUI this thread, unless it has it, and what it calls of .NET.</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void EnsureUiInitialized() { if (!t_isReady) MakeReady(); }

    private static void MakeReady()
    {
        if (!IsAvailable) return;
        if (!IsUiThread) Check(Library.Table->Init());
        // A program may have FerroUI begin before its first element, or have none: what is called of those is looked for again until their assembly gives it.
        (t_isUiThread, t_isReady) = (true, s_started != null);
        if (!t_isReady) return;
        FerroElementBridge.Register();
        Start();
    }

    private static volatile Action? s_started;

    /// <summary>FerroUI has its thread, this one, or a platform for it.</summary>
    internal static void Start() => s_started?.Invoke();

    /// <summary>Calls the action when FerroUI gets its thread or a platform, and now when this is that thread. It is the last thing the assembly of the elements gives.</summary>
    public static void WhenStarted(Action action)
    {
        s_started = action;
        if (t_isUiThread) MakeReady();
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void Check(int status) { if (status != 0) Throw(status); }

    [MethodImpl(MethodImplOptions.NoInlining)]
    private static void Throw(int status) { if (Failure(status) is { } failure) throw failure; }

    /// <summary>What a status other than 0 is in .NET. What a handler of .NET threw below the call is thrown here.</summary>
    public static Exception? Failure(int status)
    {
        if (status == (int)FerroStatus.Thrown)
        {
            FerroElementBridge.ThrowPending();
            return null;
        }
        string? message = Marshal.PtrToStringUTF8((nint)Api->ErrorText(status));
        return Failure(FerroImports.ErrorKind(), message);
    }

    /// <summary>What becomes of an exception below a call nobody of .NET made: the dispatcher throws it as one of a job.</summary>
    public static Action<Exception>? PostFailed { get; set; }

    internal static void Report(Exception e)
    {
        if (PostFailed is { } failed) failed(e);
        else FerroImports.Report(System.Text.Encoding.UTF8.GetBytes(e.ToString()));
    }
}
