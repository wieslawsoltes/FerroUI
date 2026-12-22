using System.Reflection;
using System.Text;

namespace FerroUI.Avalonia.Generator;

/// <summary>The classes of a program the library is linked into (<c>FerroClassMap</c>): for each class of .NET that FerroUI has, what enters it in FerroUI and
/// makes its object. A class FerroUI keeps to itself has nothing that enters it, and is not here. A compiler that trims keeps those whose class the program
/// uses, and with them the functions of the library they call.</summary>
internal static class ClassMapEmitter
{
    /// <param name="makes">How the object of a class is made; null for one that has none of its own.</param>
    public static string Emit(Assembly assembly, FerroApiModel ferro, IReadOnlySet<string> linked, Func<Type, string> format, Func<Type, string?> makes)
    {
        var name = $"{assembly.GetName().Name!.Replace('.', '_')}_Map";
        var classes = assembly.GetTypes().Where(t => t is { IsPublic: true, IsGenericType: false, IsInterface: false, IsValueType: false } && !linked.Contains(t.FullName!) && ferro.Classes.TryGetValue(t.Name, out var of) && of.Entry is not null)
            .OrderBy(t => ferro.Classes[t.Name].Id).ThenBy(static t => t.FullName, StringComparer.Ordinal).ToArray();
        var (map, bodies, imports, known) = (new StringBuilder(), new StringBuilder(), new StringBuilder(), new HashSet<long>());
        foreach (var type in classes)
        {
            var of = ferro.Classes[type.Name];
            if (!known.Add(of.Id)) throw new InvalidDataException($"Two classes of .NET are number {of.Id} of FerroUI: {type.FullName} is the second.");
            map.Append($"[assembly: global::System.Runtime.InteropServices.TypeMap<global::FerroUI.Avalonia.Interop.FerroClassMap>(\"{of.Id}\", typeof(global::FerroUI.Avalonia.Generated.{name}.{of.Name}_), typeof({format(type)}))]\n");
            var make = makes(type) is { } body ? $" public override object? Make() => {body};" : "";
            bodies.Append($"        internal sealed class {of.Name}_ : global::FerroUI.Avalonia.Interop.FerroClass {{ public override void Enter() {{ {(of.Entry != null ? $"{of.Entry}();" : "")} }}{make} }}\n");
            // The model has no entry for a class the C ABI was not written again for: FerroUI has it where it makes one itself.
            if (of.Entry == null) Console.WriteLine($"not entered: {type.FullName}: the C ABI has no function for the class");
            else imports.Append($"        [global::System.Runtime.InteropServices.DllImport(global::FerroUI.Avalonia.Interop.FerroNative.LibraryName, ExactSpelling = true)] private static extern long {of.Entry}();\n");
        }
        return $$"""
            {{map}}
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
