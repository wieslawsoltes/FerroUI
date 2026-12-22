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

    /// <summary>Types of which each instance owns a handle of FerroUI.</summary>
    public HashSet<string> Owned { get; private init; } = new(StringComparer.Ordinal);
    /// <summary>Classes whose instances have a small struct of FerroUI in them.</summary>
    public HashSet<string> Inline { get; private init; } = new(StringComparer.Ordinal);
    /// <summary>Abstract classes FerroUI has the objects of, with the name of the class that asks them.</summary>
    public Dictionary<string, string> Backed { get; private init; } = new(StringComparer.Ordinal);
    /// <summary>Abstract classes whose calls are records in shared memory, with the name of the class that writes them.</summary>
    public Dictionary<string, string> Recorded { get; private init; } = new(StringComparer.Ordinal);
    /// <summary>The class of the property system FerroUI has for a value that is none, as an immutable brush, by the interface of the value: an object
    /// of it has the properties of the interface.</summary>
    public Dictionary<string, string> Twins { get; private init; } = new(StringComparer.Ordinal);
    /// <summary>The enumerators of the parts of a text, with the number of the parts FerroUI finds for them.</summary>
    public Dictionary<string, string> TextParts { get; private init; } = new(StringComparer.Ordinal);
    /// <summary>The struct that has the measures of an object, by the class: they cross once, and members of the same name read them there.</summary>
    public Dictionary<string, string> Measured { get; private init; } = new(StringComparer.Ordinal);
    /// <summary>The collection a class of the media is made of, by the class: it is there from the start, and FerroUI gets its changes.</summary>
    public Dictionary<string, string> Parts { get; private init; } = new(StringComparer.Ordinal);
    /// <summary>Classes of the property system whose methods and computed members are calls.</summary>
    public HashSet<string> Asked { get; private init; } = new(StringComparer.Ordinal);
    /// <summary>How the handle of an object is found that may be one of .NET, by its type: <c>Handle({0})</c>.</summary>
    public Dictionary<string, string> Handles { get; private init; } = new(StringComparer.Ordinal);
    /// <summary>How the object of a handle is made, by its type: <c>Of({0})</c>.</summary>
    public Dictionary<string, string> Made { get; private init; } = new(StringComparer.Ordinal);

    /// <summary>The call that makes the object of FerroUI a value of .NET stands for, for as long as a call takes: {0} is the value
    /// and {1} the place of the handle. After a bar the object that has to stay alive.</summary>
    public Dictionary<string, string> Temporary { get; private init; } = new(StringComparer.Ordinal);
    /// <summary>Types that cross as their text: the function that reads it, and after a bar the text.</summary>
    public Dictionary<string, string> Texts { get; private init; } = new(StringComparer.Ordinal);

    /// <summary>What a converter from text makes, where its name does not say it.</summary>
    public Dictionary<string, string> Converters { get; private init; } = new(StringComparer.Ordinal);

    /// <summary>The functions the handwritten code of an assembly calls.</summary>
    public Dictionary<string, string[]> Calls { get; private init; } = new(StringComparer.Ordinal);

    /// <summary>The functions the runtime in <c>FerroUI.Avalonia.Interop</c> calls.</summary>
    public string[] Kernel { get; private init; } = [];

    /// <summary>Members of the classes of elements that are no calls, though FerroUI has the function.</summary>
    public HashSet<string> Idle { get; private init; } = [];
    /// <summary>Direct properties with a setter whose values FerroUI has: a property, or a class for all of its own.</summary>
    public HashSet<string> There { get; private init; } = [];
    /// <summary>Functions that read what lies in memory and call nobody: .NET need not leave its own code for one.</summary>
    public HashSet<string> Leaves { get; private init; } = [];
    /// <summary>Members that give one object as long as the element lives, and where it keeps it.</summary>
    public Dictionary<string, string> Kept { get; private init; } = [];
    /// <summary>Internal members that linked source needs.</summary>
    public HashSet<string> Internals { get; private init; } = [];

    /// <summary>Classes whose members are those of an interface of FerroUI.</summary>
    public Dictionary<string, string> Through { get; private init; } = new(StringComparer.Ordinal);

    /// <summary>Classes with the members of types of FerroUI under other names, by the class: each type with the handle of it, <c>Type:handle</c>,
    /// with bars between. A handle that is a call is one for the time of a call.</summary>
    public Dictionary<string, string> Views { get; private init; } = new(StringComparer.Ordinal);

    /// <summary>Classes that pass their members on to one object they are given or make, with the type of it.</summary>
    public Dictionary<string, string> Keeps { get; private init; } = new(StringComparer.Ordinal);
    /// <summary>What a property takes: the least and the greatest number, with bars between, and what the refusal of another one says. Without that the
    /// constructor takes the nearest.</summary>
    public Dictionary<string, string> Ranges { get; private init; } = new(StringComparer.Ordinal);
    /// <summary>Properties of which an object can have one, with spaces between.</summary>
    public Dictionary<string, string> Either { get; private init; } = new(StringComparer.Ordinal);
    /// <summary>What a text is that a class cannot read, where that is not an error of its format: <c>Argument</c>, or <c>Data</c> of a file.</summary>
    public Dictionary<string, string> Refusals { get; private init; } = new(StringComparer.Ordinal);
    /// <summary>The values objects of a type are compared by where its constructors do not say it, with spaces between.</summary>
    public Dictionary<string, string> Compared { get; private init; } = new(StringComparer.Ordinal);
    /// <summary>The methods without parameters that give a property, or its text.</summary>
    public Dictionary<string, string> Says { get; private init; } = new(StringComparer.Ordinal);
    /// <summary>The class of the runtime that does the work of an interface for the classes of these packages: its methods take the object, and then
    /// what the member takes, by the names of the parameters.</summary>
    public Dictionary<string, string> Served { get; private init; } = new(StringComparer.Ordinal);

    /// <summary>Static classes whose methods for an object are those of its class in FerroUI.</summary>
    public Dictionary<string, string> Extends { get; private init; } = new(StringComparer.Ordinal);

    /// <summary>The methods of each package that have an application run on a platform, with the platform of FerroUI, and after a colon the name it
    /// goes by where that is another one.</summary>
    public Dictionary<string, Dictionary<string, string>> Windowing { get; private init; } = new(StringComparer.Ordinal);
    /// <summary>The test programs that see the internals of the packages the official ones see them of.</summary>
    public string[] Tests { get; private init; } = [];

    public static BindTable Load(string path)
    {
        using var doc = JsonDocument.Parse(File.ReadAllText(path));
        Dictionary<string, string> Texts(JsonElement of) => of.EnumerateObject().ToDictionary(static p => p.Name, static p => p.Value.GetString()!, StringComparer.Ordinal);
        Dictionary<string, string> Read(string name) => Texts(doc.RootElement.GetProperty(name));
        string[] Names(string name) => doc.RootElement.GetProperty(name).EnumerateArray().Select(static f => f.GetString()!).ToArray();
        return new() { Keeps = Read("keeps"), Ranges = Read("ranges"), Either = Read("either"), Refusals = Read("refusals"), Compared = Read("compared"), Says = Read("says"), Served = Read("served"), Members = Read("members"), Net = Read("net"), Idle = [.. Names("idle")], There = [.. Names("there")], Leaves = [.. Names("leaves")], Kept = Read("kept"), Internals = [.. Names("internals")], Through = Read("through"), Extends = Read("extends"), Views = Read("views"), Handles = Read("handles"), Made = Read("made"), Backed = Read("backed"), Measured = Read("measured"), Parts = Read("parts"), Temporary = Read("temporary"), Texts = Read("texts"), Converters = Read("converters"), Calls = doc.RootElement.GetProperty("calls").EnumerateObject().ToDictionary(static p => p.Name, static p => p.Value.EnumerateArray().Select(static f => f.GetString()!).ToArray(), StringComparer.Ordinal), Owned = [.. Names("owned")], Inline = [.. Names("inline")], Asked = [.. Names("asked")], Recorded = Read("recorded"), Twins = Read("twins"), TextParts = Read("text_parts"), Kernel = Names("kernel"), Windowing = doc.RootElement.GetProperty("windowing").EnumerateObject().ToDictionary(static p => p.Name, p => Texts(p.Value), StringComparer.Ordinal), Tests = Names("tests") };
    }
}
