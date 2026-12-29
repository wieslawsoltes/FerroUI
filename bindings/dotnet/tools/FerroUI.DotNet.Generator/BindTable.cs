using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Text.RegularExpressions;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.CSharp.Syntax;

namespace FerroUI.DotNet.Generator;

/// <summary>What the binder cannot see by itself (<c>bindings/dotnet/bind.json</c>).</summary>
internal sealed class BindTable
{
    /// <summary>Members of the public API whose name in FerroUI is another one.</summary>
    public Dictionary<string, string> Members { get; private init; } = new(StringComparer.Ordinal);
    /// <summary>The bodies of members that exist for types of .NET only.</summary>
    public Dictionary<string, string> Net { get; private init; } = new(StringComparer.Ordinal);

    /// <summary>Types of which each instance owns a handle of FerroUI.</summary>
    public HashSet<string> Owned { get; private init; } = new(StringComparer.Ordinal);
    /// <summary>Members of a class whose objects are what their constructors were given until something needs the object: what each says before that, which is an
    /// expression or the function that takes the description.</summary>
    public Dictionary<string, string> Described { get; private init; } = new(StringComparer.Ordinal);
    /// <summary>Classes platforms derive from, whose `On…` raises its event in the thread of the user interface, whoever calls it.</summary>
    public HashSet<string> Posted { get; private init; } = new(StringComparer.Ordinal);
    /// <summary>The struct of the library an object is given to FerroUI as: its fields have the names of the properties.</summary>
    public Dictionary<string, string> Sent { get; private init; } = new(StringComparer.Ordinal);
    /// <summary>The words an object is given to FerroUI as, where the name of a property stands for its value; none are the name of its class.</summary>
    public Dictionary<string, string> Words { get; private init; } = new(StringComparer.Ordinal);
    /// <summary>Classes whose tasks go on in the call that ends them, which their documentation promises.</summary>
    public HashSet<string> AtOnce { get; private init; } = new(StringComparer.Ordinal);
    /// <summary>Classes whose objects are the library's of this package, and those derived from them: only its own functions take one.</summary>
    public HashSet<string> Ours { get; private init; } = new(StringComparer.Ordinal);
    /// <summary>Classes of which FerroUI gives back the object .NET has, and those derived from them, which <c>owned</c> has too (<c>KNOWN_…</c> in the library). The first
    /// one has what finds them.</summary>
    public string[] Known { get; private init; } = [];
    /// <summary>Classes whose instances have a small struct of FerroUI in them.</summary>
    public HashSet<string> Inline { get; private init; } = new(StringComparer.Ordinal);
    /// <summary>Abstract classes FerroUI has the objects of, with the name of the class that asks them.</summary>
    public Dictionary<string, string> Backed { get; private init; } = new(StringComparer.Ordinal);
    /// <summary>Another interface such a class has, by the one it is behind: what both say in the same words is one member, and <c>net</c> says the rest.</summary>
    public Dictionary<string, string> Also { get; private init; } = new(StringComparer.Ordinal);
    /// <summary>Classes whose calls are records in shared memory, with the name of the class that writes them, which is their own where they are not abstract.</summary>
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
    /// <summary>The property an object of .NET reads of the one FerroUI made, by its class, with the event after which it reads it again.</summary>
    public Dictionary<string, string> Taken { get; private init; } = new(StringComparer.Ordinal);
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

    /// <summary>Classes whose state the library of this package has, with the Rust file of the functions that are their members
    /// (<c>ShimEmitter.Tables.cs</c>).</summary>
    public Dictionary<string, string> Tables { get; private init; } = new(StringComparer.Ordinal);

    /// <summary>The functions the handwritten code of an assembly calls.</summary>
    public Dictionary<string, string[]> Calls { get; private init; } = new(StringComparer.Ordinal);

    /// <summary>The functions the runtime in <c>FerroUI.DotNet.Interop</c> calls.</summary>
    public string[] Kernel { get; private init; } = [];

    /// <summary>Members of the classes of elements that are no calls, though FerroUI has the function.</summary>
    public HashSet<string> Idle { get; private init; } = [];
    /// <summary>Direct properties with a setter whose values FerroUI has: a property, or a class for all of its own.</summary>
    public HashSet<string> There { get; private init; } = [];
    /// <summary>The classes only .NET makes objects of, and others have a property of: a program uses them where it makes one.</summary>
    public HashSet<string> MadeByNet { get; private init; } = [];
    /// <summary>What a property with values of a type brings when it is registered, as only those values need it: the place for a function, and the function.</summary>
    public Dictionary<string, string> Brought { get; private init; } = new(StringComparer.Ordinal);
    /// <summary>What a class does before it gives FerroUI a text to make one of its objects of.</summary>
    public Dictionary<string, string> First { get; private init; } = new(StringComparer.Ordinal);
    /// <summary>The properties FerroUI writes objects of .NET to before anybody in .NET has asked for one, by their class.</summary>
    public Dictionary<string, string> Written { get; private init; } = new(StringComparer.Ordinal);
    /// <summary>Functions that read what lies in memory and call nobody: .NET need not leave its own code for one.</summary>
    public HashSet<string> Leaves { get; private init; } = [];
    /// <summary>Functions of the C ABI that only give what is in one cell of the object, with the member of <c>FerroCells</c> that has its address.</summary>
    public Dictionary<string, string> Cells { get; private init; } = new(StringComparer.Ordinal);
    /// <summary>Members that give one object as long as the element lives, and where it keeps it; or <see cref="Given"/>, for a value of .NET the object
    /// was made with, which FerroUI does not give back.</summary>
    public Dictionary<string, string> Kept { get; private init; } = [];
    public const string Given = "given";
    /// <summary>Tables of functions that find the address of one by its name (<c>AddressOf</c>), as FerroUI calls them too.</summary>
    public HashSet<string> Found { get; private init; } = [];
    /// <summary>Types of which FerroUI does a part and the original the rest, without a state one of them would not see.</summary>
    public HashSet<string> Mixed { get; private init; } = [];

    /// <summary>Classes whose members are the numbers of an enumeration of FerroUI, by the class (<see cref="ShimEmitter.Numbered"/>).</summary>
    public Dictionary<string, string> Numbered { get; private init; } = new(StringComparer.Ordinal);
    /// <summary>Lists nobody changes by their interfaces of .NET, with the words of the error.</summary>
    public Dictionary<string, string> Unchanging { get; private init; } = new(StringComparer.Ordinal);
    /// <summary>Interfaces of plain values the runtime makes objects of, with the name of the record that has them.</summary>
    public Dictionary<string, string> Valued { get; private init; } = new(StringComparer.Ordinal);
    /// <summary>Structs that are a scope of their owner, with the two members they call of it.</summary>
    public Dictionary<string, string> Scopes { get; private init; } = new(StringComparer.Ordinal);
    /// <summary>The names of the numbers of each enumeration of FerroUI (<c>FerroShared.g.cs</c>).</summary>
    public Dictionary<string, HashSet<string>> Numbers { get; private init; } = new(StringComparer.Ordinal);
    /// <summary>Internal members and declarations (an interface, an enum, a class that keeps what it is given) that linked source needs.</summary>
    public HashSet<string> Internals { get; private init; } = [];

    /// <summary>Classes whose work FerroUI does itself, with what they say of it: they cannot be made.</summary>
    public Dictionary<string, string> Absent { get; private init; } = new(StringComparer.Ordinal);

    /// <summary>Members of the classes of elements of which the official code says it all, as `Type.Member`.</summary>
    public HashSet<string> Says { get; private init; } = [];
    /// <summary>The converters FerroUI has, with the number <c>ferro_dotnet_convert</c> knows them by.</summary>
    public Dictionary<string, string> Converting { get; private init; } = new(StringComparer.Ordinal);

    /// <summary>The classes of the items of a control that need no container.</summary>
    public Dictionary<string, string> Containers { get; private init; } = new(StringComparer.Ordinal);

    /// <summary>The defaults of properties that are objects nobody can read, by the field of the property.</summary>
    public Dictionary<string, string> Defaults { get; private init; } = new(StringComparer.Ordinal);

    /// <summary>Classes whose members are those of an interface of FerroUI.</summary>
    public Dictionary<string, string> Through { get; private init; } = new(StringComparer.Ordinal);

    /// <summary>Classes with the members of types of FerroUI under other names, by the class: each type with the handle of it, <c>Type:handle</c>,
    /// with bars between. A handle that is a call is one for the time of a call.</summary>
    public Dictionary<string, string> Views { get; private init; } = new(StringComparer.Ordinal);

    /// <summary>The interfaces an element answers through them only, by its class: the functions of the C ABI for an interface take the element.</summary>
    public Dictionary<string, string> Viewed { get; private init; } = new(StringComparer.Ordinal);

    /// <summary>Classes that pass their members on to one object they are given or make, with the type of it.</summary>
    public Dictionary<string, string> Keeps { get; private init; } = new(StringComparer.Ordinal);
    /// <summary>What a property takes: the least and the greatest number, with bars between, and what the refusal of another one says. Without that the
    /// constructor takes the nearest. <c>when</c> has a condition for the value <c>{0}</c> there, <c>apart</c> flags that exclude each other, two by two.</summary>
    public Dictionary<string, string> Ranges { get; private init; } = new(StringComparer.Ordinal);
    /// <summary>What a property says as long as it has nothing but the default of its type.</summary>
    public Dictionary<string, string> Unset { get; private init; } = new(StringComparer.Ordinal);
    /// <summary>Properties of which an object can have one, with spaces between.</summary>
    public Dictionary<string, string> Either { get; private init; } = new(StringComparer.Ordinal);
    /// <summary>What a text is that a class cannot read, where that is not an error of its format: <c>Argument</c>, or <c>Data</c> of a file.</summary>
    public Dictionary<string, string> Refusals { get; private init; } = new(StringComparer.Ordinal);
    /// <summary>The values objects of a type are compared by where its constructors do not say it, with spaces between. A text with a question mark is the same
    /// where there is none as where it is empty.</summary>
    public Dictionary<string, string> Compared { get; private init; } = new(StringComparer.Ordinal);
    /// <summary>The class of the runtime that does the work of an interface for the classes of these packages: its methods take the object, and then
    /// what the member takes, by the names of the parameters.</summary>
    public Dictionary<string, string> Served { get; private init; } = new(StringComparer.Ordinal);

    /// <summary>The class that asks FerroUI for the members of an interface, by the interface (<c>ShimEmitter.Services.cs</c>). With <c>path</c> after
    /// it an object is a file or a folder, and otherwise a service of a window.</summary>
    public Dictionary<string, string> Services { get; private init; } = new(StringComparer.Ordinal);

    /// <summary>Static classes whose methods for an object are those of its class in FerroUI.</summary>
    public Dictionary<string, string> Extends { get; private init; } = new(StringComparer.Ordinal);

    /// <summary>Static classes whose methods go through a tree, with the name of the tree.</summary>
    public Dictionary<string, string> Walks { get; private init; } = new(StringComparer.Ordinal);
    /// <summary>Members that are one function of FerroUI, which takes what the arguments and the fields of the object say, by the names of its parameters: the
    /// function, and after a bar what happens with its answer {0}.</summary>
    public Dictionary<string, string> Fed { get; private init; } = new(StringComparer.Ordinal);
    /// <summary>Static classes with the names of what they keep beside objects of .NET (<c>ShimEmitter.Beside.cs</c>).</summary>
    public Dictionary<string, string> Beside { get; private init; } = new(StringComparer.Ordinal);
    /// <summary>Static classes whose methods turn a value into one of another package, with the Rust file that has a function for each (<c>ShimEmitter.Turned.cs</c>).</summary>
    public Dictionary<string, string> Turned { get; private init; } = new(StringComparer.Ordinal);
    /// <summary>Classes made of functions, with the question whether an object {0} is one their functions take: a constructor goes on to one with
    /// functions of any object (<c>ShimEmitter.Fitted.cs</c>).</summary>
    public Dictionary<string, string> Fitted { get; private init; } = new(StringComparer.Ordinal);
    /// <summary>Formats of FerroUI that are providers of formats in .NET.</summary>
    public HashSet<string> Formats { get; private init; } = [];
    /// <summary>What a class gives the class above it for a parameter none of its own constructors has: <c>type=Wheel</c>.</summary>
    public Dictionary<string, string> Above { get; private init; } = [];
    /// <summary>Properties that are what FerroUI has above an element in one of its trees, by its number (<c>FerroTree</c>).</summary>
    public Dictionary<string, string> Trees { get; private init; } = new(StringComparer.Ordinal);
    /// <summary>Classes whose properties FerroUI has at places in the object, with the class of the runtime that reads them (<c>places</c> of <c>bridge.json</c>).</summary>
    public Dictionary<string, string> Placed { get; private init; } = new(StringComparer.Ordinal);
    /// <summary>What such a class reads, as `FerroLayout.DesiredSize`, with its type.</summary>
    public Dictionary<string, string> Places { get; private init; } = new(StringComparer.Ordinal);
    /// <summary>Methods that have nothing to do where all of these properties hold, or are what they are given (<c>PreviousMeasure=availableSize</c>, <c>value&lt;=Most</c>), with spaces between.</summary>
    public Dictionary<string, string> Needless { get; private init; } = new(StringComparer.Ordinal);
    /// <summary>The interface of the platform a window may have in .NET, by the class of the window: FerroUI's window hears what it says.</summary>
    public Dictionary<string, string> Heard { get; private init; } = new(StringComparer.Ordinal);
    /// <summary>Attached properties the platform of a window is told each value of, which may be one of .NET, by the class that has them: the name, the interface
    /// of the platform and its method, with bars between. `Add…` and `Remove…` of the class combine a callback the interface has (<c>ShimEmitter.Combined.cs</c>).</summary>
    public Dictionary<string, string> Told { get; private init; } = [];
    /// <summary>Constructors that take no null, though what they do is only to keep what they are given.</summary>
    public HashSet<string> Refused { get; private init; } = [];
    /// <summary>Classes that keep the lists FerroUI has for what a constructor is given: the function of the library that gives them as numbers, and what
    /// its first argument says from 1 on (a static property, <c>new</c>, <c>given</c>).</summary>
    public Dictionary<string, string> Listed { get; private init; } = [];
    /// <summary>The headers whose functions the library has with a feature of its own, by the name without <c>ferroui_</c>, and the feature. Without
    /// it a call answers that there is no such thing.</summary>
    public Dictionary<string, string> Features { get; private init; } = new(StringComparer.Ordinal);

    /// <summary>The methods of each package that have an application run on a platform, with the platform of FerroUI, and after a colon the name it
    /// goes by where that is another one.</summary>
    public Dictionary<string, Dictionary<string, string>> Windowing { get; private init; } = new(StringComparer.Ordinal);
    /// <summary>The test programs that see the internals of the packages the official ones see them of.</summary>
    public string[] Tests { get; private init; } = [];

    public static BindTable Load(string path, ProjectionProfile? repoProfile = null)
    {
        using var doc = JsonDocument.Parse(File.ReadAllText(path));
        // What scripts/dotnet_leaves.py finds in the sources of FerroUI.
        using var leaves = JsonDocument.Parse(File.ReadAllText(Path.Combine(Path.GetDirectoryName(path)!, "leaves.json")));
        Dictionary<string, string> Texts(JsonElement of) => of.EnumerateObject().ToDictionary(static p => p.Name, static p => p.Value.GetString()!, StringComparer.Ordinal);
        // A table nothing reads is one a merge lost: what it says would be missing without a word.
        var unread = doc.RootElement.EnumerateObject().Select(static p => p.Name).Where(static name => name != "about").ToHashSet(StringComparer.Ordinal);
        JsonElement Table(string name) { unread.Remove(name); return doc.RootElement.GetProperty(name); }
        Dictionary<string, string> Read(string name) => Texts(Table(name));
        string[] Names(string name) => Table(name).EnumerateArray().Select(static f => f.GetString()!).ToArray();
        var cells = Regex.Matches(File.ReadAllText(Path.Combine(Path.GetDirectoryName(path)!, "src", $"{(repoProfile ?? ProjectionProfile.Current).Target.SupportPrefix}.Interop", "Generated", "FerroCells.g.cs")), @"<c>(ferro_\w+)</c>[^\n]*\n[^\n]*\n    public static nint (\w+)\(");
        var shared = CSharpSyntaxTree.ParseText(File.ReadAllText(Path.Combine(Path.GetDirectoryName(path)!, "src", $"{(repoProfile ?? ProjectionProfile.Current).Target.SupportPrefix}.Interop", "Generated", "FerroShared.g.cs")));
        var numbers = shared.GetCompilationUnitRoot().DescendantNodes().OfType<EnumDeclarationSyntax>().ToDictionary(static e => e.Identifier.Text, static e => e.Members.Select(static m => m.Identifier.Text).ToHashSet(StringComparer.Ordinal), StringComparer.Ordinal);
        var calls = CSharpSyntaxTree.ParseText(File.ReadAllText(Path.Combine(Path.GetDirectoryName(path)!, "src", $"{(repoProfile ?? ProjectionProfile.Current).Target.SupportPrefix}.Interop", "Generated", "FerroManagedCalls.g.cs")));
        var places = calls.GetCompilationUnitRoot().DescendantNodes().OfType<MethodDeclarationSyntax>().Where(static m => m.Parent is ClassDeclarationSyntax && m.ParameterList.Parameters is [{ Identifier.Text: "element" }])
            .ToDictionary(static m => $"{((ClassDeclarationSyntax)m.Parent!).Identifier.Text}.{m.Identifier.Text}", static m => (m.ReturnType is RefTypeSyntax by ? by.Type : m.ReturnType).ToString(), StringComparer.Ordinal);
        // One on a line: branches add to it at the same time.
        var table = new BindTable
        {
            Above = Read("above"),
            Absent = Read("absent"),
            Also = Read("also"),
            Asked = [.. Names("asked")],
            AtOnce = [.. Names("at_once")],
            Backed = Read("backed"),
            Brought = Read("brought"),
            Calls = Table("calls").EnumerateObject().ToDictionary(static p => p.Name, static p => p.Value.EnumerateArray().Select(static f => f.GetString()!).ToArray(), StringComparer.Ordinal),
            Cells = cells.ToDictionary(static c => c.Groups[1].Value, static c => c.Groups[2].Value, StringComparer.Ordinal),
            Compared = Read("compared"),
            Containers = Read("containers"),
            Converters = Read("converters"),
            Converting = Read("converting"),
            Defaults = Read("defaults"),
            Described = Read("described"),
            Either = Read("either"),
            Extends = Read("extends"),
            Features = Read("features"),
            First = Read("first"),
            Fitted = Read("fitted"),
            Formats = [.. Names("formats")],
            Found = [.. Names("found")],
            Handles = Read("handles"),
            Heard = Read("heard"),
            Idle = [.. Names("idle")],
            Inline = [.. Names("inline")],
            Internals = [.. Names("internals")],
            Keeps = Read("keeps"),
            Kept = Read("kept"),
            Kernel = Names("kernel"),
            Known = Names("known"),
            Leaves = [.. leaves.RootElement.GetProperty("leaves").EnumerateArray().Select(static f => f.GetString()!)],
            Listed = Read("listed"),
            Made = Read("made"),
            Measured = Read("measured"),
            Members = Read("members"),
            Mixed = [.. Names("mixed")],
            Needless = Read("needless"),
            Net = Read("net"),
            Ours = [.. Names("ours")],
            Numbered = Read("numbered"),
            Numbers = numbers,
            Owned = [.. Names("owned")],
            Parts = Read("parts"),
            Placed = Read("placed"),
            Places = places,
            Posted = [.. Names("posted")],
            Ranges = Read("ranges"),
            Recorded = Read("recorded"),
            Refusals = Read("refusals"),
            Refused = [.. Names("refused")],
            Says = [.. Names("says")],
            Sent = Read("sent"),
            Scopes = Read("scopes"),
            Served = Read("served"),
            Services = Read("services"),
            Tables = Read("tables"),
            Taken = Read("taken"),
            Temporary = Read("temporary"),
            Tests = Names("tests"),
            TextParts = Read("text_parts"),
            Texts = Read("texts"),
            There = [.. Names("there")],
            MadeByNet = [.. Names("made_by_net")],
            Written = Read("written"),
            Through = Read("through"),
            Told = Read("told"),
            Trees = Read("trees"),
            Turned = Read("turned"), Beside = Read("beside"),
            Twins = Read("twins"),
            Unchanging = Read("unchanging"),
            Unset = Read("unset"),
            Valued = Read("valued"),
            Views = Read("views"),
            Viewed = Read("viewed"),
            Walks = Read("walks"),
            Fed = Read("fed"),
            Windowing = Table("windowing").EnumerateObject().ToDictionary(static p => p.Name, p => Texts(p.Value), StringComparer.Ordinal),
            Words = Read("words"),
        };
        return unread.Count == 0 ? table : throw new InvalidDataException($"bind.json has tables nobody reads: {string.Join(", ", unread)}.");
    }
}
