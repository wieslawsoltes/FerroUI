using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using System.Text.Json;
using System.Text.RegularExpressions;

namespace FerroUI.DotNet.Generator;

/// <summary>A parameter as the C header declares it.</summary>
internal sealed record AbiParameter(string Type, string Name);

/// <summary>A value of a Rust signature: its name and its shape (<c>f64</c>, <c>&amp;str</c>, <c>enum:ferroui_base::…</c>).</summary>
internal sealed record AbiValue(string Name, string Shape);

/// <summary>A member of a Rust type, or a free function, with the C function that calls it and the one that takes small structs by value.</summary>
internal sealed record AbiItem(string Kind, string Name, string Owner, string Path, string? Function, string? Receiver, AbiValue[] Parameters, string Output, string? ByValue = null);

/// <summary>A Rust type: a class of the object model, a struct with a C layout, an opaque struct (with a layout too when it is small) or an interface.</summary>
internal sealed record AbiType(string Kind, string Name, string Path, string? Struct, string? Handle, (string Name, long Value)[] Variants, string? ValueStruct = null)
{
    /// <summary>The names of the fields of a struct, private ones too.</summary>
    public string[] Fields { get; init; } = [];
    /// <summary>The shapes of the fields.</summary>
    public string[] FieldShapes { get; init; } = [];
    /// <summary>The traits a type derives, as they are written.</summary>
    public string Derives { get; init; } = "";
}

/// <summary>The C ABI of FerroUI as the binder sees it: the API model with the Rust signatures, and the C declarations of the headers.</summary>
internal sealed partial class AbiModel
{
    public Dictionary<string, AbiType> Types { get; } = new(StringComparer.Ordinal);
    public Dictionary<string, List<AbiType>> TypesByName { get; } = new(StringComparer.Ordinal);
    public Dictionary<string, List<AbiItem>> Members { get; } = new(StringComparer.Ordinal);
    public Dictionary<string, AbiParameter[]> Functions { get; } = new(StringComparer.Ordinal);
    /// <summary>The functions that answer with a constant.</summary>
    public HashSet<string> Constants { get; } = new(StringComparer.Ordinal);
    public Dictionary<string, (string Type, string Name)[]> Structs { get; } = new(StringComparer.Ordinal);
    /// <summary>The structs of the library .NET fills, with the types of Rust.</summary>
    public Dictionary<string, (string Type, string Name)[]> Sent { get; } = new(StringComparer.Ordinal);

    public static AbiModel Load(string fullModelDirectory, string repoRoot, IReadOnlyList<string> crates)
    {
        var model = new AbiModel();
        foreach (var parts in crates.Select(static crate => crate.Split(':')))
        {
            var path = Path.Combine(fullModelDirectory, parts[0] + ".json");
            if (File.Exists(path)) model.Read(path, parts.ElementAtOrDefault(1));
        }
        model.ReadPure(Path.Combine(repoRoot, "bindings", "model", "ferroui-api.json"));
        foreach (var header in Directory.GetDirectories(Path.Combine(repoRoot, "src"), "FerroUI.CApi*").SelectMany(d => Directory.Exists(Path.Combine(d, "include")) ? Directory.GetFiles(Path.Combine(d, "include"), "*.h") : []))
            model.ReadHeader(File.ReadAllText(header), CrateName(Path.GetFileName(Path.GetDirectoryName(Path.GetDirectoryName(header))!)), Path.GetFileNameWithoutExtension(header).Replace("ferroui_", "", StringComparison.Ordinal));
        // Compat C ABI headers may export a struct whose Rust type moved to another crate without a generated `c_struct` entry yet.
        foreach (var key in model.Types.Keys.ToArray())
        {
            var t = model.Types[key];
            if (t.Kind != "struct" || t.Struct != null || t.ValueStruct != null || t.Handle != null || t.Fields.Length == 0) continue;
            var matches = model.Structs.Where(s => s.Key.StartsWith("Ferro", StringComparison.Ordinal) && s.Key.EndsWith(t.Name, StringComparison.Ordinal) && s.Value.Length == t.Fields.Length).Select(static s => s.Key).ToArray();
            if (matches.Length != 1) continue;
            var updated = t with { Struct = matches[0] };
            model.Types[key] = updated;
            var list = model.TypesByName[t.Name];
            int idx = list.IndexOf(t);
            if (idx >= 0) list[idx] = updated;
        }
        // Compat C ABI headers may also export functions for items whose Rust definition moved or became generic.
        foreach (var (owner, list) in model.Members)
        {
            var ownerShort = owner[(owner.LastIndexOf("::", StringComparison.Ordinal) + 2)..];
            var prefix = "ferro_" + Snake(ownerShort) + "_";
            for (int i = 0; i < list.Count; i++)
            {
                var item = list[i];
                if (item.Function != null) continue;
                var candidate = prefix + item.Name;
                if (!model.Functions.ContainsKey(candidate)) continue;
                var ps = item.Parameters;
                if (ps.Any(static p => p.Shape.StartsWith("&generic:", StringComparison.Ordinal) && p.Name == "visual"))
                    ps = [.. ps.Select(static p => p.Shape.StartsWith("&generic:", StringComparison.Ordinal) && p.Name == "visual" ? p with { Shape = "&class:ferroui_base::Visual" } : p)];
                list[i] = item with { Function = candidate, Parameters = ps };
            }
        }
        // A file of members can be there with a feature only, or on some platforms.
        var native = Path.Combine(repoRoot, "bindings", "dotnet", "native", "src");
        var optional = OptionalModule().Matches(File.ReadAllText(Path.Combine(native, "lib.rs"))).ToDictionary(static m => m.Groups[2].Value, static m => m.Groups[1].Value, StringComparer.Ordinal);
        foreach (Match found in Directory.GetFiles(native, "*.rs").SelectMany(static file => SentStruct().Matches(File.ReadAllText(file))))
            model.Sent[found.Groups[1].Value] = [.. SentField().Matches(found.Groups[2].Value).Select(static field => (field.Groups[2].Value, field.Groups[1].Value))];
        foreach (var file in Directory.GetFiles(native, "members*.rs").Order(StringComparer.Ordinal)) model.ReadNative(File.ReadAllText(file), "crate::" + Path.GetFileNameWithoutExtension(file), optional.GetValueOrDefault(Path.GetFileNameWithoutExtension(file)));
        return model;
    }

    /// <param name="only">The one type of a crate whose others have names that types of another crate have too.</param>
    private void Read(string path, string? only)
    {
        using var doc = JsonDocument.Parse(File.ReadAllText(path));
        foreach (var item in doc.RootElement.GetProperty("items").EnumerateArray())
        {
            string kind = Text(item, "kind")!, name = Text(item, "name")!, full = Text(item, "path")!;
            if (only != null && !full.Split("::").Contains(only)) continue;
            switch (kind)
            {
                case "struct" or "class" or "trait" or "enum":
                    var variants = item.TryGetProperty("variants", out var list)
                        ? list.EnumerateArray().Select(v => (v.GetProperty("name").GetString()!, v.TryGetProperty("value", out var n) && n.ValueKind == JsonValueKind.Number ? n.GetInt64() : 0)).ToArray() : [];
                    var type = new AbiType(kind, name, full, Text(item, "c_struct"), Text(item, "c_handle"), variants, Text(item, "c_value_struct"))
                        { Fields = item.TryGetProperty("fields", out var fields) ? fields.EnumerateArray().Select(static f => Text(f, "name") ?? "").ToArray() : [], FieldShapes = fields.ValueKind == JsonValueKind.Array ? fields.EnumerateArray().Select(ShapeOf).ToArray() : [], Derives = Text(item, "derives") ?? "" };
                    Types[full] = type;
                    if (!TypesByName.TryGetValue(name, out var same)) TypesByName[name] = same = [];
                    same.Add(type);
                    break;
                case "method" or "static_method" or "constructor" or "trait_method" or "function" when item.TryGetProperty("signature", out var signature):
                    int cut = full.LastIndexOf("::", StringComparison.Ordinal);
                    var owner = full[..cut];
                    var member = new AbiItem(kind, Named(name), owner, full, Text(item, "c_function"), Text(signature, "receiver"),
                        signature.TryGetProperty("params", out var ps) ? ps.EnumerateArray().Select(p => new AbiValue(Named(Text(p, "name") ?? ""), ShapeOf(p))).ToArray() : [],
                        signature.TryGetProperty("output", out var output) ? ShapeOf(output) : "unit", Text(item, "c_by_value"));
                    Add(member);
                    break;
                case "assoc_const" when Text(item, "c_function") != null:
                    Add(new AbiItem(kind, Snake(name), full[..full.LastIndexOf("::", StringComparison.Ordinal)], full, Text(item, "c_function"), null, [], ShapeOf(item), Text(item, "c_by_value")));
                    Constants.UnionWith(new[] { Text(item, "c_function"), Text(item, "c_by_value") }.OfType<string>());
                    break;
            }
        }
    }

    /// <summary>A name of Rust as the names of C# read: a number belongs to the word before it.</summary>
    /// <summary>A name of FerroUI as it is compared with one of .NET: `type_` is `type` there.</summary>
    public static string Named(string name) => NumberPattern().Replace(name.TrimEnd('_'), "$1");

    private void Add(AbiItem item)
    {
        if (!Members.TryGetValue(item.Owner, out var members)) Members[item.Owner] = members = [];
        members.Add(item);
    }

    private static string ShapeOf(JsonElement value) => Text(value, "shape") ?? Text(value, "type") ?? "";
    private static string? Text(JsonElement e, string name) => e.TryGetProperty(name, out var v) && v.ValueKind == JsonValueKind.String ? v.GetString() : null;

    /// <summary>The crate of each function.</summary>
    public Dictionary<string, string> CrateOf { get; } = new(StringComparer.Ordinal);

    private static string CrateName(string directory) => "ferroui_capi" + string.Concat(directory["FerroUI.CApi".Length..].Split('.', StringSplitOptions.RemoveEmptyEntries).Select(static part => "_" + part.ToLowerInvariant()));

    /// <summary>The header of each function of a crate that is made of features.</summary>
    public Dictionary<string, string> AreaOf { get; } = new(StringComparer.Ordinal);

    /// <summary>What each function of its own needs that is not always there: a feature of the library, or a platform (`cfg` of Rust).</summary>
    public Dictionary<string, string> NeedOf { get; } = new(StringComparer.Ordinal);

    private void ReadHeader(string text, string crate, string area)
    {
        text = Comments().Replace(text, "");
        foreach (Match m in StructPattern().Matches(text))
            Structs[m.Groups[1].Value] = m.Groups[2].Value.Split(';', StringSplitOptions.TrimEntries | StringSplitOptions.RemoveEmptyEntries).Select(static f => Split(f)).Select(static f => (f.Item1, Named(f.Item2))).ToArray();
        foreach (Match m in FunctionPattern().Matches(text))
        {
            var ps = m.Groups[2].Value.Trim();
            CrateOf[m.Groups[1].Value] = crate;
            if (crate is not ("ferroui_capi" or "ferroui_capi_base" or "ferroui_capi_controls"))
                AreaOf[m.Groups[1].Value] = area == "platform_compat" && m.Groups[1].Value.StartsWith("ferro_headless_", StringComparison.Ordinal) ? "headless" : area;
            Functions[m.Groups[1].Value] = ps is "" or "void" ? [] : SplitParameters(ps).Select(static p => { var (type, name) = Split(p); return new AbiParameter(type, name); }).ToArray();
        }
    }

    /// <summary>The parameters at the commas that are not inside the parentheses of a function pointer.</summary>
    private static List<string> SplitParameters(string text)
    {
        var parts = new List<string>();
        int depth = 0, from = 0;
        for (int i = 0; i < text.Length; i++)
        {
            if (text[i] == '(') depth++;
            else if (text[i] == ')') depth--;
            else if (text[i] == ',' && depth == 0) { parts.Add(text[from..i]); from = i + 1; }
        }
        parts.Add(text[from..]);
        return parts;
    }

    private static (string Type, string Name) Split(string declaration)
    {
        declaration = Spaces().Replace(declaration.Trim(), " ");
        if (declaration.Contains("(*")) return ("callback", Regex.Match(declaration, @"\(\*\s*(\w+)").Groups[1].Value);
        int at = declaration.Length;
        while (at > 0 && (char.IsLetterOrDigit(declaration[at - 1]) || declaration[at - 1] is '_' or '[' or ']')) at--;
        return (declaration[..at].Trim().Replace(" *", "*"), declaration[at..]);
    }

    public static string Snake(string name)
    {
        if (name.Contains('_') || name.Length > 1 && name.All(static c => char.IsUpper(c) || char.IsDigit(c))) return name.ToLowerInvariant();
        name = name.Replace("UInt", "Uint", StringComparison.Ordinal).Replace("BiDi", "Bidi", StringComparison.Ordinal).Replace("biDi", "bidi", StringComparison.Ordinal);
        var sb = new StringBuilder(name.Length + 8);
        for (int i = 0; i < name.Length; i++)
        {
            if (char.IsUpper(name[i]) && i > 0 && (!char.IsUpper(name[i - 1]) || i + 1 < name.Length && char.IsLower(name[i + 1]))) sb.Append('_');
            sb.Append(char.ToLowerInvariant(name[i]));
        }
        return sb.ToString();
    }

    [GeneratedRegex(@"typedef struct (\w+) \{(.*?)\}", RegexOptions.Singleline)] private static partial Regex StructPattern();
    [GeneratedRegex(@"^\w[\w \*]*?\b(ferro_\w+)\s*\(([^;]*)\)\s*;", RegexOptions.Multiline)] private static partial Regex FunctionPattern();
    [GeneratedRegex(@"/\*.*?\*/|//[^\n]*", RegexOptions.Singleline)] private static partial Regex Comments();
    [GeneratedRegex(@"_(\d)")] private static partial Regex NumberPattern();
    [GeneratedRegex(@"#\[cfg\(([^\]]+)\)\]\s*(?:pub )?mod (members\w*);")] private static partial Regex OptionalModule();
    [GeneratedRegex(@"\s+")] private static partial Regex Spaces();
}
