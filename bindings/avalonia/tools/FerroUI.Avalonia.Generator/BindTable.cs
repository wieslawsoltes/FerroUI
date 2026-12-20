using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json;

namespace FerroUI.Avalonia.Generator;

/// <summary>What the binder cannot see by itself (<c>bindings/avalonia/bind.json</c>).</summary>
internal sealed class BindTable
{
    /// <summary>Members of the public API whose name in FerroUI is another one.</summary>
    public Dictionary<string, string> Members { get; private init; } = new(StringComparer.Ordinal);
    /// <summary>The bodies of members that exist for types of .NET only.</summary>
    public Dictionary<string, string> Net { get; private init; } = new(StringComparer.Ordinal);

    /// <summary>The functions the runtime in <c>FerroUI.Avalonia.Interop</c> calls.</summary>
    public string[] Kernel { get; private init; } = [];

    /// <summary>Members of the classes of elements that are no calls, though FerroUI has the function.</summary>
    public HashSet<string> Idle { get; private init; } = [];

    public static BindTable Load(string path)
    {
        using var doc = JsonDocument.Parse(File.ReadAllText(path));
        Dictionary<string, string> Read(string name) => doc.RootElement.GetProperty(name).EnumerateObject().ToDictionary(static p => p.Name, static p => p.Value.GetString()!, StringComparer.Ordinal);
        return new() { Members = Read("members"), Net = Read("net"), Idle = doc.RootElement.TryGetProperty("idle", out var idle) ? idle.EnumerateArray().Select(static m => m.GetString()!).ToHashSet(StringComparer.Ordinal) : [], Kernel = doc.RootElement.GetProperty("kernel").EnumerateArray().Select(static f => f.GetString()!).ToArray() };
    }
}
