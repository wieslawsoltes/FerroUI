using System.Collections.Generic;

namespace Avalonia.Own.Things;

/// <summary>What a document binds to by its type: a class of an application whose namespace begins like those of the framework.</summary>
public class Shelf
{
    public List<string> Books { get; } = ["first", "second"];
    public Dictionary<string, int> Places { get; } = new() { ["top"] = 3 };
    public string AvaloniaNotes => "note";
}
