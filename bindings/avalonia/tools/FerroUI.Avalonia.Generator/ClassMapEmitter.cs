using System.Reflection;
using System.Text;

namespace FerroUI.Avalonia.Generator;

/// <summary>The classes of a program the library is linked into (<c>FerroClassMap</c>): for each class of .NET that FerroUI has, what enters it in FerroUI and
/// makes its object. A class FerroUI keeps to itself has nothing that enters it, and is not here. A compiler that trims keeps those whose class the program
/// uses, and with them the functions of the library they call.</summary>
internal static class ClassMapEmitter
{
    /// <param name="madeByNet">The classes a program uses where it makes an object of them: the type alone is in every program, as another class has a property of it.</param>
    /// <param name="written">The properties FerroUI writes objects of .NET to before anybody in .NET has asked for one.</param>
    /// <param name="makes">How the object of a class is made; null for one that has none of its own.</param>
    public static string Emit(Assembly assembly, FerroApiModel ferro, IReadOnlySet<string> linked, Func<Type, string> format, IReadOnlySet<string> madeByNet, IReadOnlyDictionary<string, string> written, Func<Type, string?> makes)
    {
        var name = $"{assembly.GetName().Name!.Replace('.', '_')}_Map";
        var classes = assembly.GetTypes().Where(t => t is { IsVisible: true, IsGenericType: false, IsInterface: false, IsValueType: false } && !linked.Contains(t.FullName!) && ferro.Classes.TryGetValue(t.Name, out var of) && of.Entry is not null)
            .OrderBy(t => ferro.Classes[t.Name].Id).ThenBy(static t => t.FullName, StringComparer.Ordinal).ToArray();
        var (map, entries, bodies, imports, known, parts) = (new StringBuilder(), new StringBuilder(), new StringBuilder(), new StringBuilder(), new HashSet<long>(), new SortedSet<string>(StringComparer.Ordinal));
        foreach (var type in classes)
        {
            var of = ferro.Classes[type.Name];
            if (!known.Add(of.Id)) throw new InvalidDataException($"Two classes of .NET are number {of.Id} of FerroUI: {type.FullName} is the second.");
            // The compiler keeps the entry where the class is in use, and one of these where the member of it is that an object is asked for.
            var (entry, isMade) = ($"global::FerroUI.Avalonia.Generated.{name}.{of.Name}_", madeByNet.Contains(type.FullName!));
            map.Append($"[assembly: global::System.Runtime.InteropServices.TypeMap<global::FerroUI.Avalonia.Interop.FerroClassMap>(\"{of.Id}\", typeof({entry}), typeof({(isMade ? entry : format(type))}))]\n");
            if (isMade) entries.Append($"namespace {type.Namespace}\n{{\n    partial class {type.Name}\n    {{\n        internal override global::System.Type? ClassEntry => typeof({entry});\n    }}\n}}\n");
            var make = makes(type) is { } body ? $" public override object? Make() => {body};" : "";
            if (written.TryGetValue(type.FullName!, out var properties)) make += $" public override void Place() {{ {string.Concat(properties.Split(' ').Select(one => $"_ = {format(type)}.{one}Property.Slot; "))}}}";
            // With what the binding has for this class and for those above it.
            var needs = ferro.PartsOf(of).ToArray();
            parts.UnionWith(needs);
            var entered = needs.Length == 0 ? $"=> {of.Entry}();" : $"{{ {of.Entry}(); {string.Concat(needs.Select(static part => part + "(); "))}}}";
            bodies.Append($"        [{of.Name}_] internal sealed class {of.Name}_ : global::FerroUI.Avalonia.Interop.FerroClass {{ public override void Enter() {entered}{make} }}\n");
            imports.Append($"        [global::System.Runtime.InteropServices.DllImport(global::FerroUI.Avalonia.Interop.FerroNative.LibraryName, ExactSpelling = true)] private static extern long {of.Entry}();\n");
        }
        foreach (var part in parts)
            imports.Append($"        [global::System.Runtime.InteropServices.DllImport(global::FerroUI.Avalonia.Interop.FerroNative.LibraryName, ExactSpelling = true)] private static extern void {part}();\n");
        return $$"""
            {{map}}
            {{entries}}
            namespace FerroUI.Avalonia.Generated
            {
                internal static class {{name}}
                {
            {{bodies}}
            {{imports}}    }
            }

            """;
    }
}
