using System;
using System.Collections.Concurrent;
using System.Runtime.InteropServices;
using System.Text;

namespace FerroUI.Avalonia.Interop;

/// <summary>The types FerroUI knows the classes of .NET by: those of its own classes, and one for each class of .NET that derives from
/// them. Selectors, themes and properties go by them.</summary>
public static unsafe partial class FerroClasses
{
    private static readonly ConcurrentDictionary<Type, nint> s_types = new();

    [LibraryImport(FerroNative.LibraryName, EntryPoint = "ferro_avalonia_type")] private static partial nint TypeOf(long id);
    [LibraryImport(FerroNative.LibraryName, EntryPoint = "ferro_avalonia_class")] private static partial nint Class(byte* name, int length, nint parent);
    [LibraryImport(FerroNative.LibraryName, EntryPoint = "ferro_avalonia_class_style_key")] private static partial void StyleKey(nint type, nint key);
    [LibraryImport(FerroNative.LibraryName, EntryPoint = "ferro_avalonia_make")] private static partial ulong Make(nint type, nint data, FerroMade* made);

    /// <summary>The type of a class. A class of this package is the one of its name.</summary>
    public static nint Of(Type type) => s_types.TryGetValue(type, out var known) ? known : s_types.GetOrAdd(type, Find);

    private static nint Find(Type type)
    {
        bool isOwn = IsOwn?.Invoke(type) == true;
        if (isOwn && FerroIds.TypeIdByName.TryGetValue(type.Name, out var id) && id > 0) return TypeOf(id);
        // 0 is the class of all objects.
        if (type.BaseType is not { } parent || parent == typeof(object)) return TypeOf(0);
        nint above = Of(parent);
        // A class of this package that FerroUI has no counterpart of is its base class there.
        if (isOwn) return above;
        var name = Encoding.UTF8.GetBytes(type.FullName ?? type.Name);
        fixed (byte* text = name) return Class(text, name.Length, above);
    }

    /// <summary>Whether a class is one of this package.</summary>
    public static Func<Type, bool>? IsOwn { get; set; }

    /// <summary>Has the objects of a class take the theme of another.</summary>
    public static void SetStyleKey(Type type, Type key)
    {
        if (Of(type) is not 0 and var one && Of(key) is not 0 and var other && one != other) StyleKey(one, other);
    }

    private static readonly ConcurrentDictionary<Type, (nint Type, int Number)> s_made = new();
    private static int s_number;
    [ThreadStatic] private static int s_count;

    /// <summary>The type the objects of a class are made as: one of .NET for each class, also of this package, so that FerroUI tells .NET what
    /// happens to them.</summary>
    private static (nint, int) MadeAs(Type type)
    {
        // Two threads that meet here leave a number unused.
        int number = System.Threading.Interlocked.Increment(ref s_number);
        nint known = Of(type);
        if (IsOwn?.Invoke(type) != true) return (known, number);
        var name = Encoding.UTF8.GetBytes(type.FullName ?? type.Name);
        fixed (byte* text = name) return (Class(text, name.Length, known), number);
    }

    /// <summary>Makes the object of FerroUI for one of .NET, whose weak handle is <paramref name="data"/>, and gives the addresses of the object and of its record.</summary>
    public static ulong Make(Type type, nint data, out FerroMade made)
    {
        // Who makes many elements in one job lets none of the dispatcher run that releases those nobody has any more.
        if ((++s_count & 63) == 0 && FerroHandleRegistry.IsPending) FerroHandleRegistry.DrainPendingReleases();
        var (known, number) = s_made.GetOrAdd(type, MadeAs);
        FerroMade at = default;
        ulong handle = Make(known, data, &at);
        if (at.Record != 0) ((FerroRecord*)at.Record)->Class = number;
        made = at;
        return handle;
    }
}
