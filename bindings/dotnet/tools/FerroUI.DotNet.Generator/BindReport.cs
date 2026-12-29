using System;
using System.Collections.Generic;
using System.Linq;
using System.Reflection;

namespace FerroUI.DotNet.Generator;

/// <summary>How much of the public API the binder can write as calls of the C ABI, and what keeps it from the rest.</summary>
internal static class BindReport
{
    public static readonly string[] Crates = ["ferroui_base", "ferroui_controls", "ferroui_controls_opengl", "ferroui_system", "ferroui_markup", "ferroui_markup_xaml", "ferroui_controls_color_picker", "ferroui_headless", "ferroui_themes_fluent", "ferroui_themes_simple", "ferroui_skia", "ferroui_skia_core", "ferroui_designer_support", "ferroui_harfbuzz", "ferroui_linuxframebuffer", "ferroui_browser", "ferroui_x11", "ferroui_platform_integration:XEmbedPlug", "ferroui_platform_integration:LinuxFramebufferLifetime", "ferroui_platform_integration:BrowserFerroView", "ferroui_platform_integration:HeadlessWindowExtensions", "ferroui_win32:KeyInterop",
        "ferroui_opengl:GlVersion", "ferroui_opengl:CompositionGlTextureInfo", "ferroui_opengl:ICompositionGlContext", "ferroui_opengl:ICompositionGlTexture", "ferroui_opengl:ICompositionGlTextureLease", "ferroui_opengl:IGlContext",
        "ferroui_opengl:ExternalObjectsOpenGlExtensionFeature", "ferroui_opengl:IGlContextExternalObjectsFeature", "ferroui_opengl:IGlExternalSemaphore", "ferroui_opengl:IGlExternalImageTexture",
        "ferroui_dialogs:FerroDialogsInternalViewModelBase", "ferroui_dialogs:ManagedFileChooserFilterViewModel", "ferroui_dialogs:ManagedFileChooserItemType", "ferroui_dialogs:ManagedFileChooserItemViewModel", "ferroui_dialogs:ManagedFileChooserViewModel"];

    public static int Run(AbiModel model, string root, IReadOnlyList<Assembly> assemblies)
    {
        Console.WriteLine($"{model.Types.Count} types, {model.Functions.Count} C functions, {model.Structs.Count} C structs");
        var binder = new AbiBinder(model, static t => "global::" + (t.FullName ?? t.Name).Replace('+', '.'), BindTable.Load(System.IO.Path.Combine(root, "bindings", "dotnet", "bind.json")));
        var reasons = new Dictionary<string, (int Count, string Example)>(StringComparer.Ordinal);
        var samples = new List<string>();
        var missing = new List<(string Why, string Type, string Name)>();
        int all = 0, bound = 0, wrappers = 0;
        var perType = new Dictionary<string, (int All, int Bound, int Wrappers)>(StringComparer.Ordinal);
        void Note(Type t, int a, int b, int w) { var k = t.Name.Split('`')[0]; var v = perType.GetValueOrDefault(k); perType[k] = (v.All + a, v.Bound + b, v.Wrappers + w); }
        void Count(Type t, string name, string? body)
        {
            all++; Note(t, 1, body != null || binder.Why.Contains("no handle yet", StringComparison.Ordinal) ? 1 : 0, 0);
            if (body != null) { bound++; if (bound % 211 == 0) samples.Add($"{t.Name}.{name} {body}"); return; }
            missing.Add((binder.Why, t.Name, name));
            var (n, example) = reasons.GetValueOrDefault(binder.Why, (0, $"{t.Name}.{name}"));
            reasons[binder.Why] = (n + 1, example);
        }
        foreach (var assembly in assemblies)
        {
            int from = all, done = bound;
            foreach (var t in assembly.GetExportedTypes().Where(static t => !t.IsInterface && !t.IsEnum && t.BaseType?.FullName != "System.MulticastDelegate"))
            {
                const BindingFlags Own = BindingFlags.Public | BindingFlags.Instance | BindingFlags.Static | BindingFlags.DeclaredOnly;
                var fields = t.GetFields(Own).Select(static f => f.Name).ToHashSet(StringComparer.Ordinal);
                foreach (var p in t.GetProperties(Own).Where(static p => p.GetIndexParameters().Length == 0))
                {
                    if (fields.Contains(p.Name + "Property")) { wrappers++; Note(t, 0, 0, 1); continue; }
                    if (p.GetMethod?.IsPublic == true) Count(t, p.Name, binder.Getter(t, p));
                    if (p.SetMethod?.IsPublic == true) Count(t, "set " + p.Name, binder.Setter(t, p));
                }
                foreach (var c in t.GetConstructors(Own).Where(static c => !c.IsStatic))
                    if (binder.FormOf(t).Form != Form.Element) Count(t, "new", binder.Constructor(t, c));
                foreach (var m in t.GetMethods(Own).Where(static m => !m.IsSpecialName && m.Name is not ("Equals" or "GetHashCode" or "ToString")))
                {
                    if (m.Name.Length > 3 && m.Name[..3] is "Get" or "Set" && fields.Contains(m.Name[3..] + "Property")) { wrappers++; Note(t, 0, 0, 1); continue; }
                    Count(t, m.Name, binder.Method(t, m));
                }
            }
            if (all > from) Console.WriteLine($"  {assembly.GetName().Name,-32} {bound - done,5} of {all - from,5}");
        }
        if (Environment.GetEnvironmentVariable("BIND_REPORT") is { } file)
            System.IO.File.WriteAllLines(file, perType.Select(static p => $"{p.Key}\t{p.Value.All}\t{p.Value.Bound}\t{p.Value.Wrappers}")); // bind-report.tsv
        Console.WriteLine($"{bound} of {all} members bound, {binder.Used.Count} C functions; {wrappers} more are properties of the property system");
        foreach (var (why, (n, example)) in reasons.OrderByDescending(static r => r.Value.Count).Take(60)) Console.WriteLine($"{n,6}  {why,-60} {example}");
        Console.WriteLine("value types: " + string.Join("; ", assemblies.SelectMany(static a => a.GetExportedTypes()).Where(t => binder.FormOf(t).Form == Form.Value)
            .Select(t => $"{t.Name} [{string.Join(" ", missing.Where(m => m.Type == t.Name).Select(static m => m.Name + ":" + m.Why))}]")));
        Console.WriteLine();
        foreach (var why in (string[])["no such member", "no C function", "no such type"])
            Console.WriteLine($"{why}: " + string.Join(", ", missing.Where(m => m.Why == why).GroupBy(static m => m.Type).OrderByDescending(static g => g.Count()).Take(70).Select(static g => $"{g.Key} {g.Count()} ({string.Join(" ", g.Take(3).Select(static m => m.Name))})")));
        Console.WriteLine();
        foreach (var s in samples) Console.WriteLine(s);
        return 0;
    }
}
