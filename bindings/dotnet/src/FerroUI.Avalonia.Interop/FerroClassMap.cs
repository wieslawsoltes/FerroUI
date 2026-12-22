using System.Diagnostics.CodeAnalysis;
using System.Globalization;
using System.Runtime.CompilerServices;

[assembly: TypeMapAssemblyTarget<FerroUI.Avalonia.Interop.FerroClassMap>("Avalonia.Base")]
[assembly: TypeMapAssemblyTarget<FerroUI.Avalonia.Interop.FerroClassMap>("Avalonia.Controls")]

namespace FerroUI.Avalonia.Interop;

/// <summary>A class of .NET that FerroUI has, in a program the library is linked into. It is an attribute of itself: a compiler ahead of time keeps the type of an
/// entry of the map for what it is, not for the objects it has, and what a type it keeps has as an attribute is kept with its code. Nobody reads the attribute: that
/// takes the half megabyte of code that reads attributes into a program. It has no fields, so that an object of it is one without its constructor.</summary>
[AttributeUsage(AttributeTargets.Class)]
public abstract class FerroClass : Attribute
{
    /// <summary>Has FerroUI know the class, with how one is made and what the theme has for it.</summary>
    public abstract void Enter();

    /// <summary>The object of .NET for one FerroUI made; null for a class that has none of its own.</summary>
    public virtual object? Make() => null;

    /// <summary>Gives the properties of the class their place that FerroUI writes objects of .NET to before anybody in .NET has asked for one.</summary>
    public virtual void Place() { }
}

/// <summary>The classes of a program the library is linked into, by the numbers FerroUI has for them (<c>FerroClasses.g.cs</c>): a compiler that trims leaves those
/// the program uses, and the linker what they need of the library. In any other program the library has all classes, and nothing asks here.</summary>
public sealed class FerroClassMap
{
    private static readonly FerroClass?[] s_classes = new FerroClass?[FerroIds.LastType + 1];

    private FerroClassMap() { }

    /// <summary>Has FerroUI know the classes. Before a theme is made: it has what it needs for these.</summary>
    internal static void Enter()
    {
        var map = TypeMapping.GetOrCreateExternalTypeMapping<FerroClassMap>();
        for (int number = 1; number < s_classes.Length; number++)
        {
            s_classes[number] = Of(map, number.ToString(CultureInfo.InvariantCulture));
            s_classes[number]?.Enter();
        }
        FerroImports.ClassesEntered();
    }

    /// <summary>Does what an entry is for that has a name in place of the number of a class, where the program has the class it is for.</summary>
    public static void Enter(string name) => Of(TypeMapping.GetOrCreateExternalTypeMapping<FerroClassMap>(), name)?.Enter();

    [UnconditionalSuppressMessage("Trimming", "IL2067", Justification = "The class is an attribute of itself, which keeps its methods; it has no fields.")]
    private static FerroClass? Of(IReadOnlyDictionary<string, Type> map, string name)
        => map.TryGetValue(name, out var type) ? (FerroClass)RuntimeHelpers.GetUninitializedObject(type) : null;

    /// <summary>Controls start: what FerroUI writes of the classes of the program has its place.</summary>
    public static void Place()
    {
        foreach (var known in s_classes) known?.Place();
    }

    /// <summary>Whether the program has the class of an entry.</summary>
    internal static bool Has(Type entry) => Array.Exists(s_classes, known => known?.GetType() == entry);

    /// <summary>What makes the object for one of the class with this number; null where the program does not have the class.</summary>
    public static Func<object?>? MakerOf(long number) => (ulong)number < (ulong)s_classes.Length && s_classes[number] is { } known ? known.Make : null;
}
