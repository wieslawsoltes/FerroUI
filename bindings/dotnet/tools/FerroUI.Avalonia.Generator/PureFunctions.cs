using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json;

namespace FerroUI.Avalonia.Generator;

/// <summary>A part of the body of a function that only computes (<c>pure</c> of the API model, docs/c-abi-generator.md, section 10).
/// <paramref name="Text"/> is what the part names: a local, a field, a type, a function, a number.</summary>
internal sealed record Tree(string Op, Tree[] Parts, string Text = "")
{
    public const string Name = "name", Block = "block", Field = "field";

    public static Tree Read(JsonElement e)
    {
        switch (e.ValueKind)
        {
            case JsonValueKind.String: return new(Name, [], e.GetString()!);
            case JsonValueKind.Number: return new("i32", [], e.GetRawText());
            case JsonValueKind.True or JsonValueKind.False: return new("bool", [], e.GetRawText());
        }
        var parts = e.EnumerateArray().ToArray();
        if (parts.Length == 0 || parts[0].ValueKind == JsonValueKind.Array) return new(Block, [.. parts.Select(Read)]);
        var op = parts[0].GetString()!;
        Tree[] From(int first) => [.. parts.Skip(first).Select(Read)];
        return op switch
        {
            "f64" or "f32" or "u32" or "i64" or "u64" or "u8" or "u16" or "i8" or "i16" or "default" or "fail" => new(op, [], parts[1].GetString()!),
            "let" or "set" or "as" or "call" => new(op, From(2), parts[1].GetString()!),
            "." => new(op, [Read(parts[1])], parts[2].GetString()!),
            "enum" => new(op, [new(Name, [], parts[2].GetString()!)], parts[1].GetString()!),
            "new" => new(op, [.. parts.Skip(2).Select(static f => new Tree(Field, [Read(f[1])], f[0].GetString()!))], parts[1].GetString()!),
            "match" => new(op, [Read(parts[1]), Read(parts[3]), Read(parts[4])], parts[2].GetString()!),
            _ => new(op, From(1)),
        };
    }

    /// <summary>How many parts it has in all.</summary>
    public int Size => 1 + Parts.Sum(static p => p.Size);
    public int Uses(string name) => (Op == Name && Text == name ? 1 : 0) + Parts.Sum(p => p.Uses(name));
}

/// <summary>A function of FerroUI that only computes.</summary>
internal sealed record PureFunction(string Path, AbiValue[] Parameters, string Returns, Tree[] Body)
{
    /// <summary>The expression it is, when it has no statements before it.</summary>
    public Tree? Expression => Body is [{ Op: "return" } only] ? only.Parts[0] : null;
}

internal sealed partial class AbiModel
{
    /// <summary>The functions that only compute, by their paths.</summary>
    public Dictionary<string, PureFunction> Pure { get; } = new(StringComparer.Ordinal);

    private void ReadPure(string path)
    {
        using var doc = JsonDocument.Parse(File.ReadAllText(path));
        if (!doc.RootElement.TryGetProperty("pure", out var functions)) return;
        foreach (var f in functions.EnumerateArray())
            Pure[f.GetProperty("path").GetString()!] = new(f.GetProperty("path").GetString()!,
                f.TryGetProperty("params", out var ps) ? [.. ps.EnumerateArray().Select(static p => new AbiValue(p[0].GetString()!, p[1].GetString()!))] : [],
                f.GetProperty("returns").GetString()!, [.. f.GetProperty("body").EnumerateArray().Select(Tree.Read)]);
    }
}
