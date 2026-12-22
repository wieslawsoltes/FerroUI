namespace FerroUI.Avalonia.Interop;

/// <summary>The properties whose changes a class of this package reacts to itself, in <c>OnPropertyChanged</c> or <c>OnOwnPropertyChanged</c>;
/// without names all of them. .NET is told those (<see cref="FerroChanges"/>). <c>tools/hears.py</c> writes the names from the handlers.</summary>
[AttributeUsage(AttributeTargets.Class, Inherited = false, AllowMultiple = true)]
public sealed class FerroHearsAttribute(params string[] names) : Attribute
{
    public bool Hears(string name) => names.Length == 0 || Array.IndexOf(names, name) >= 0;
}

/// <summary>The same for a class of the original that is compiled unchanged and is not partial, so that it takes no attribute.</summary>
[AttributeUsage(AttributeTargets.Assembly, AllowMultiple = true)]
public sealed class FerroHearsOfAttribute(Type type, params string[] names) : Attribute
{
    private static readonly System.Collections.Concurrent.ConcurrentDictionary<System.Reflection.Assembly, FerroHearsOfAttribute[]> s_known = new();
    public static bool Hears(Type type, string name)
    {
        foreach (var one in s_known.GetOrAdd(type.Assembly, static assembly => (FerroHearsOfAttribute[])assembly.GetCustomAttributes(typeof(FerroHearsOfAttribute), false)))
            if (one.Type == type && Array.IndexOf(one.Names, name) >= 0) return true;
        return false;
    }

    public Type Type => type;
    public string[] Names => names;
}
