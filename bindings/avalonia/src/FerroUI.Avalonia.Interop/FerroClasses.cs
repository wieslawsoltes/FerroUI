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
    [LibraryImport(FerroNative.LibraryName, EntryPoint = "ferro_avalonia_make")] private static partial ulong Make(nint type, nint* address);

    /// <summary>The type of a class, or 0 for one that derives from none of FerroUI. A class of this package is the one of its name.</summary>
    public static nint Of(Type type) => s_types.TryGetValue(type, out var known) ? known : s_types.GetOrAdd(type, Find);

    private static nint Find(Type type)
    {
        bool isOwn = IsOwn?.Invoke(type) == true;
        if (isOwn && FerroIds.TypeIdByName.TryGetValue(type.Name, out var id) && id > 0) return TypeOf(id);
        if (type.BaseType is not { } parent || Of(parent) is not (not 0 and var above)) return 0;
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

    /// <summary>Makes the object of FerroUI for one of a class, and gives its address.</summary>
    public static ulong Make(Type type, out nint address)
    {
        nint at = 0;
        ulong handle = Of(type) is not 0 and var known ? Make(known, &at) : 0;
        address = at;
        return handle;
    }
}
