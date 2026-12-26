using System;
using System.Collections.Generic;
using System.IO;
using System.Text;
using System.Text.Json;
using System.Text.RegularExpressions;

namespace FerroUI.Avalonia.Generator;

internal sealed partial class FerroApiModel
{
    public int AbiVersion { get; set; }
    public long Fingerprint { get; set; }
    public Dictionary<string, FerroClassInfo> Classes { get; } = new(StringComparer.Ordinal);
    public Dictionary<string, FerroPropertyInfo> Properties { get; } = new(StringComparer.Ordinal);
    public Dictionary<string, FerroEventInfo> Events { get; } = new(StringComparer.Ordinal);

    /// <summary>The functions that offer what the binding has for one class alone, by that class (<c>native/src/class_parts.rs</c>).</summary>
    public Dictionary<string, string> Parts { get; } = new(StringComparer.Ordinal);

    [GeneratedRegex(@"^    (ferro_avalonia_class_\w+): (\w+) \{", RegexOptions.Multiline)]
    private static partial Regex Part();

    /// <summary>Reads the parts, each of a class FerroUI has.</summary>
    public void ReadParts(string source)
    {
        foreach (Match part in Part().Matches(source)) Parts.Add(Classes[part.Groups[2].Value].Name, part.Groups[1].Value);
    }

    /// <summary>The parts of a class and of those above it, the highest first.</summary>
    public IEnumerable<string> PartsOf(FerroClassInfo of)
    {
        var above = of.BaseName is { } name && Classes.TryGetValue(name, out var known) ? PartsOf(known) : [];
        return Parts.TryGetValue(of.Name, out var part) ? above.Append(part) : above;
    }

    public static FerroApiModel Load(string jsonPath)
    {
        var model = new FerroApiModel();
        using var doc = JsonDocument.Parse(File.ReadAllText(jsonPath));
        var root = doc.RootElement;
        model.AbiVersion = root.GetProperty("abi_version").GetInt32();
        model.Fingerprint = root.GetProperty("fingerprint").GetInt64();

        foreach (var c in root.GetProperty("classes").EnumerateArray())
        {
            var info = new FerroClassInfo(
                c.GetProperty("id").GetInt64(),
                c.GetProperty("name").GetString()!,
                c.TryGetProperty("base", out var b) && b.ValueKind == JsonValueKind.String ? b.GetString() : null,
                c.TryGetProperty("creatable", out var cr) && cr.GetBoolean(),
                c.TryGetProperty("control", out var ct) && ct.GetBoolean(),
                c.TryGetProperty("children", out var ch) && ch.ValueKind == JsonValueKind.String ? ch.GetString()! : "none",
                c.GetProperty("entry").GetString());
            model.Classes[info.Name] = info;
        }

        foreach (var p in root.GetProperty("properties").EnumerateArray())
        {
            var name = p.GetProperty("name").GetString()!;
            var id = p.GetProperty("id").GetInt64();
            string kind = "parsed";
            if (p.TryGetProperty("declarations", out var decls) && decls.GetArrayLength() > 0)
            {
                var first = decls[0];
                if (first.TryGetProperty("value", out var val) && val.TryGetProperty("kind", out var k))
                    kind = k.GetString() ?? "parsed";
            }
            model.Properties[name] = new FerroPropertyInfo(id, name, kind);
        }

        foreach (var e in root.GetProperty("events").EnumerateArray())
        {
            var name = e.GetProperty("name").GetString()!;
            var id = e.GetProperty("id").GetInt64();
            model.Events[name] = new FerroEventInfo(id, name);
        }

        return model;
    }

    public static string SanitizeIdent(string raw)
    {
        var sb = new StringBuilder(raw.Length + 4);
        foreach (var ch in raw)
        {
            sb.Append(char.IsLetterOrDigit(ch) || ch == '_' ? ch : '_');
        }
        if (sb.Length == 0 || char.IsDigit(sb[0])) sb.Insert(0, '_');
        var s = sb.ToString();
        return s is "Object" or "String" or "Event" or "Delegate" or "Type" ? "_" + s : s;
    }
}

internal sealed record FerroClassInfo(long Id, string Name, string? BaseName, bool Creatable, bool Control, string Children, string? Entry);
internal sealed record FerroPropertyInfo(long Id, string Name, string Kind);
internal sealed record FerroEventInfo(long Id, string Name);
