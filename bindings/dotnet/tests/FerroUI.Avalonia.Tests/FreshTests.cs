using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Text.Json;

namespace FerroUI.Avalonia.Tests;

internal static partial class Program
{
    /// <summary>What a new object of each class answers is compared with what the official packages do (<c>fresh.json</c>). <c>fresh-differs.json</c> has the answers that are others here, by the
    /// reason, with the class and the property; an answer that is the same again goes out of it. With the environment variable <c>FRESH</c> the answers go to that file.</summary>
    private static void TestFresh()
    {
        var culture = CultureInfo.CurrentCulture;
        CultureInfo.CurrentCulture = CultureInfo.GetCultureInfo("en-US");
        SortedDictionary<string, SortedDictionary<string, string>> ours;
        try { ours = Fresh.Read(static name => Assembly.Load(name)); }
        finally { CultureInfo.CurrentCulture = culture; }
        if (Environment.GetEnvironmentVariable("FRESH") is { Length: > 0 } file) File.WriteAllText(file, JsonSerializer.Serialize(ours, new JsonSerializerOptions { WriteIndented = true }));
        var official = Given<SortedDictionary<string, SortedDictionary<string, string>>>("fresh.json");
        var reasons = Given<Dictionary<string, string[]>>("fresh-differs.json").SelectMany(static one => one.Value.Select(name => (Name: name, Reason: one.Key))).ToDictionary(static one => one.Name, static one => one.Reason);

        var others = new SortedDictionary<string, string>(StringComparer.Ordinal);
        foreach (var type in official.Keys.Union(ours.Keys))
            if (!ours.TryGetValue(type, out var here)) others[type] = "no class here";
            else if (!official.TryGetValue(type, out var there)) others[type] = "a class of these packages alone";
            else
                foreach (var name in there.Keys.Union(here.Keys))
                    if (there.GetValueOrDefault(name) is var said && here.GetValueOrDefault(name) is var answer && said != answer) others[$"{type}.{name}"] = $"{said ?? "as above"} -> {answer ?? "as above"}";

        var unknown = others.Where(one => !reasons.ContainsKey(one.Key)).Select(static one => $"{one.Key}: {one.Value}").ToArray();
        Assert(unknown.Length == 0, $"{unknown.Length} answers of new objects are others than those of the official packages, and no reason is known: {string.Join("; ", unknown.Take(40))}");
        // What a machine has may be the same on another one.
        var over = reasons.Where(one => !others.ContainsKey(one.Key) && !one.Value.StartsWith("Of the machine", StringComparison.Ordinal)).Select(static one => one.Key).ToArray();
        Assert(over.Length == 0, $"these answers are those of the official packages again, so fresh-differs.json has no reason for them: {string.Join("; ", over)}");

        static T Given<T>(string name)
        {
            using var stream = Assembly.GetExecutingAssembly().GetManifestResourceStream(name)!;
            return JsonSerializer.Deserialize<T>(stream)!;
        }
    }
}
