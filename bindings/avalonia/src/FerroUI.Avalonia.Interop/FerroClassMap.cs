using System.Globalization;

[assembly: TypeMapAssemblyTarget<FerroUI.Avalonia.Interop.FerroClassMap>("Avalonia.Base")]
[assembly: TypeMapAssemblyTarget<FerroUI.Avalonia.Interop.FerroClassMap>("Avalonia.Controls")]
[assembly: TypeMapAssemblyTarget<FerroUI.Avalonia.Interop.FerroClassMap>("Avalonia.Skia")]

namespace FerroUI.Avalonia.Interop;

/// <summary>A class of .NET that FerroUI has, in a program the library is linked into.</summary>
public abstract class FerroClass
{
    /// <summary>Has FerroUI know the class, with how one is made and what the theme has for it.</summary>
    public virtual void Enter() { }

    /// <summary>The object of .NET for one FerroUI made; null for a class that has none of its own.</summary>
    public virtual object? Make() => null;
}

/// <summary>The classes of a program the library is linked into, by the numbers FerroUI has for them (<c>FerroClasses.g.cs</c>): a compiler that trims leaves those
/// the program uses, and the linker what they need of the library. In any other program the library has all classes, and nothing asks here.</summary>
public sealed class FerroClassMap
{
    private static readonly FerroClass?[] s_classes = new FerroClass?[FerroIds.LastType + 1];

    private FerroClassMap() { }

    /// <summary>The object for a class of .NET that has a name here and no number.</summary>
    public static object? Named(string? name)
        => name != null && TypeMapping.GetOrCreateExternalTypeMapping<FerroClassMap>().TryGetValue(name, out var type) ? ((FerroClass)RuntimeHelpers.GetUninitializedObject(type)).Make() : null;

    /// <summary>Has FerroUI know the classes. Before a theme is made: it has what it needs for these.</summary>
    internal static void Enter()
    {
        var map = TypeMapping.GetOrCreateExternalTypeMapping<FerroClassMap>();
        for (int number = 1; number < s_classes.Length; number++)
        {
            if (!map.TryGetValue(number.ToString(CultureInfo.InvariantCulture), out var type)) continue;
            var known = s_classes[number] = (FerroClass)RuntimeHelpers.GetUninitializedObject(type);
            known.Enter();
        }
        FerroImports.ClassesEntered();
    }

    /// <summary>What makes the object for one of the class with this number; null where the program does not have the class.</summary>
    public static Func<object?>? MakerOf(long number) => (ulong)number < (ulong)s_classes.Length && s_classes[number] is { } known ? known.Make : null;
}
