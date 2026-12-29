using System;
using System.Collections.Generic;
using System.Linq;
using System.Reflection;
using System.Text.RegularExpressions;

namespace FerroUI.DotNet.Generator;

/// <summary>Fills the members of the classes of elements that the emitter leaves without a body, with calls of the C ABI. What is virtual
/// stays as it is: FerroUI calls it, through the hooks of the bridge. So does what <c>bind.json</c> names under <c>idle</c>.</summary>
internal static partial class ElementBinder
{
    private const BindingFlags Own = BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance | BindingFlags.Static | BindingFlags.DeclaredOnly;
    private const string Flush = "global::FerroUI.DotNet.Interop.FerroChanges.TakeIfPending(); ";

    public static string Fill(string code, Assembly assembly, AbiBinder binder, AbiModel model, Func<Type, string> format, BindTable table, PropertyFacts facts, ProjectionProfile? profile = null)
    {
        var lines = code.Split('\n');
        var types = assembly.GetTypes().Where(t => !t.IsNested && t.IsPublic && !t.IsGenericType && binder.FormOf(t).Form == Form.Element).ToDictionary(static t => t.FullName!, StringComparer.Ordinal);
        // A class whose members are those of an interface FerroUI has.
        foreach (var name in table.Through.Keys) if (assembly.GetType(name) is { } through) types[name.Split('`')[0]] = through;
        string space = "";
        // A class inside another one has direct properties of its own.
        Type? type = null, inside = null;
        for (int i = 0; i < lines.Length; i++)
        {
            var line = lines[i];
            if (line.StartsWith("namespace ", StringComparison.Ordinal)) space = line[10..].Trim();
            else if (ClassPattern().Match(line) is { Success: true } found) (type, inside) = (types.GetValueOrDefault($"{space}.{found.Groups[1].Value}"), null);
            else if (line is "    }") type = inside = null;
            else if (type != null && InnerPattern().Match(line) is { Success: true } inner) inside = assembly.GetType($"{type.FullName}+{inner.Groups[1].Value}");
            else if (line is "        }") inside = null;
            else if (type != null && Direct(inside ?? type, lines, i, binder, format, table, facts)) continue;
            else if (type != null && Idle().Match(line) is { Success: true } body && !line.Contains(" virtual ", StringComparison.Ordinal) && !line.Contains(" override ", StringComparison.Ordinal) && !line.Contains(" abstract ", StringComparison.Ordinal))
                lines[i] = Body(type, table.Through.TryGetValue(type.FullName!, out var through) ? assembly.GetType(through)! : type, line, body, binder, model, format, table) ?? line;
        }
        Direct(lines);
        Raising(lines);
        code = string.Join('\n', lines);
        // The structs the functions take by value have their names from the binder.
        foreach (var taken in types.Values.SelectMany(static t => t.GetMethods(Own)).SelectMany(static m => m.GetParameters()).Select(static p => p.ParameterType).Distinct()) binder.HasLayout(taken);
        return binder.Used.Count == 0 || code.Contains("using FerroAbi ", StringComparison.Ordinal) ? code : code.Replace("#pragma warning disable\n",
            $"#pragma warning disable\nusing FerroAbi = global::{ShimEmitter.AbiSpace((profile ?? ProjectionProfile.Current).MapAssemblyToTarget(assembly.GetName().Name!), profile)}.FerroAbi;\nusing FerroBound = global::FerroUI.DotNet.Interop.FerroBound;\nusing GC = global::System.GC;\n");
    }

    /// <summary>A member <c>On…</c> raises the event of its name, where that is a plain one of the class: what calls it, calls it for that.</summary>
    private static void Raising(string[] lines)
    {
        var events = new HashSet<string>(StringComparer.Ordinal);
        for (int i = 0; i < lines.Length; i++)
        {
            if (ClassPattern().IsMatch(lines[i]))
            {
                events.Clear();
                for (int at = i + 1; at < lines.Length && lines[at] is not "    }"; at++) if (PlainEvent().Match(lines[at]) is { Success: true } found) events.Add(found.Groups[1].Value);
            }
            else if (Raiser().Match(lines[i]) is { Success: true } raiser && events.Contains(raiser.Groups[2].Value)) lines[i] = $"{raiser.Groups[1].Value}=> {raiser.Groups[2].Value}?.Invoke({(raiser.Groups[3].Success ? raiser.Groups[3].Value : "this")}, e);";
        }
    }

    /// <summary>A direct property whose value FerroUI has, as every one without a setter and those <c>bind.json</c> names under <c>there</c>, is read there, and
    /// FerroUI tells its changes.</summary>
    private static bool Direct(Type type, string[] lines, int at, AbiBinder binder, Func<Type, string> format, BindTable table, PropertyFacts facts)
    {
        var (get, set) = (DirectGet().Match(lines[at]), DirectSet().Match(lines[at]));
        var name = (get.Success ? get : set).Groups[2].Value;
        if (name.Length == 0 || type.GetField(name + "Property", Own)?.FieldType.Name != "DirectProperty`2" || type.GetProperty(name, Own) is not { } property) return false;
        var of = property.PropertyType;
        // An internal setter: the property itself can not be set, and FerroUI has the value.
        bool isAsked = set.Groups[3].Value == "internal ", isThere = isAsked || table.There.Contains(type.FullName!) || table.There.Contains($"{type.FullName}.{name}");
        // An object only .NET knows, or a template, is read as the value FerroUI has of its property; an interface an element has is made of the element.
        bool isObject = (get.Success || isThere) && (of.FullName == "System.Object" || of.FullName == ProjectionProfile.Current.Source.Namespace("Controls.Templates.IDataTemplate"));
        if (set.Success ? !isThere : !isObject && !of.IsValueType && of.FullName != "System.String" && binder.FormOf(of).Form != Form.Element && !table.Made.ContainsKey(of.FullName!)) return false;
        // Its class has the setter for itself, and the property can be set.
        bool isOwn = get.Success && facts.Properties.GetValueOrDefault($"{type.FullName}.{name}Property")?.Writes == true;
        if ((isObject ? $"=> ({format(of)})global::{ProjectionProfile.Current.Source.Namespace("Controls.NativeResources")}.Own(this, {name}Property.FerroPropertyId);" : binder.Getter(type, property)) is not { } read) return false;
        // An internal setter nobody asks for (`internals`), which FerroUI has none for, is not there.
        if ((set.Success || isOwn ? binder.Setter(type, property) ?? (isAsked && !table.Internals.Contains($"{type.FullName}.set_{name}") ? "" : null) : "") is not { } write) return false;
        (read, write) = Kept(type, property, read, write, table);
        for (int above = at - 1; !ClassPattern().IsMatch(lines[above]); above--)
        {
            if (DirectField().Match(lines[above]) is not { Success: true } field || field.Groups[2].Value != name) continue;
            lines[above] = lines[above].Replace($"static _ => {field.Groups[3].Value}, null", $"static o => o.{name}, {(set.Success && !isAsked || isOwn ? $"static (o, v) => o.{name} = v" : "null")}").TrimEnd(';') + ".InFerro();";
            break;
        }
        lines[at] = $"{((get.Success ? get : set).Groups[1].Value + name).Replace("        ", "        unsafe ")} {{ get {Flushed(read)} {(write.Length > 0 ? $"{(isOwn ? "private " : set.Groups[3].Value)}set {Entered(write)} " : "")}}}";
        return true;
    }

    /// <summary>Takes the setter from a direct property that can only be read where its class can set the value: a binding and a style are refused.</summary>
    public static string WithoutSetters(string code, PropertyFacts facts)
    {
        var lines = code.Split('\n');
        string space = "", type = "";
        for (int i = 0; i < lines.Length; i++)
        {
            if (lines[i].StartsWith("namespace ", StringComparison.Ordinal)) space = lines[i][10..].Trim();
            else if (ClassPattern().Match(lines[i]) is { Success: true } found) type = found.Groups[1].Value;
            else if (DirectSetter().Match(lines[i]) is { Success: true } set && facts.Properties.GetValueOrDefault($"{space}.{type}.{set.Groups[1].Value}Property")?.Writes == false)
                lines[i] = lines[i].Replace(set.Groups[2].Value, "null", StringComparison.Ordinal);
        }
        return string.Join('\n', lines);
    }

    /// <summary>The code of a package without elements FerroUI has: its direct properties have their accessors too.</summary>
    public static string WithAccessors(string code)
    {
        var lines = code.Split('\n');
        Direct(lines);
        return string.Join('\n', lines);
    }

    /// <summary>A direct property that can be set has its accessors: its value is kept in a field, given to FerroUI and told.</summary>
    private static void Direct(string[] lines)
    {
        var fields = new Dictionary<string, (int Line, string Type, string Initial)>(StringComparer.Ordinal);
        for (int i = 0; i < lines.Length; i++)
        {
            if (ClassPattern().IsMatch(lines[i])) fields.Clear();
            else if (DirectField().Match(lines[i]) is { Success: true } field) fields[field.Groups[2].Value] = (i, field.Groups[1].Value, field.Groups[3].Value);
            else if (DirectSet().Match(lines[i]) is { Success: true } set && fields.TryGetValue(set.Groups[2].Value, out var of))
            {
                var name = set.Groups[2].Value;
                lines[of.Line] = lines[of.Line].Replace($"static _ => {of.Initial}, null", $"static o => o.{name}, static (o, v) => o.{name} = v");
                lines[i] = $"{set.Groups[1].Value}{name} {{ get; {set.Groups[3].Value}set => SetAndRaise({name}Property, ref field, value); }}{(of.Initial.StartsWith("default", StringComparison.Ordinal) ? "" : $" = {of.Initial};")}";
            }
        }
    }

    /// <summary>How many classes a method makes the objects of.</summary>
    private const int Group = 8;

    /// <summary>What makes the objects of the classes of elements, by the number FerroUI has for a class: for those it made itself. Classes
    /// whose source is linked do in .NET what they do: FerroUI has no objects of them, and they are named to the runtime.</summary>
    public static string EmitClasses(Assembly assembly, AbiBinder binder, FerroApiModel ferro, Func<Type, string> format, IReadOnlySet<string> linked, ProjectionProfile? profile = null)
    {
        var own = assembly.GetTypes().Where(t => t is { IsVisible: true, IsGenericType: false } && linked.Contains(t.FullName!) && IsObject(t)).OrderBy(static t => t.FullName, StringComparer.Ordinal).ToArray();
        bool IsMade(Type t) => !linked.Contains(t.FullName ?? "") && t is { IsVisible: true, IsAbstract: false, IsGenericType: false } && (IsMedia(t) || binder.FormOf(t) is (Form.Element, { } type) && type.Name == t.Name)
            && (ferro.Classes.ContainsKey(t.Name) || binder.IsBeside(t)) && (t.GetConstructor(BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic, null, Type.EmptyTypes, null) is { IsPrivate: false, IsFamily: false } || (t.Namespace == ProjectionProfile.Current.Source.Namespace("Controls.Primitives") && t.Name is "AdornerLayer" or "OverlayLayer" or "OverlayPopupHost" or "PopupRoot"));
        var classes = assembly.GetTypes().Where(IsMade).OrderBy(static t => t.FullName, StringComparer.Ordinal).ToArray();
        // The classes of a crate beside the model are there once the assembly has offered it (offered.rs), and have their numbers of the library then.
        var offer = classes.Any(binder.IsBeside) ? $"global::FerroUI.DotNet.Interop.FerroImports.OfferControls{assembly.GetName().Name!.Split('.')[^1]}();" : null;
        var numbers = string.Join(", ", classes.Select(t => binder.IsBeside(t) ? $"global::FerroUI.DotNet.Interop.FerroImports.TypeBeside(\"{t.Name}\")" : "global::FerroUI.DotNet.Interop.FerroIds.Types." + FerroApiModel.SanitizeIdent(t.Name)));
        var p = profile ?? ProjectionProfile.Current; string name = p.MapAssemblyToTarget(assembly.GetName().Name!).Replace('.', '_') + "_Classes";
        // The runtime of the first assembly asks for its own itself (`FerroObjects`): nothing is done for them before the program begins.
        bool isFirst = own.Length == 0 && offer == null && assembly.GetName().Name == (profile ?? ProjectionProfile.Current).SourceAssembly("Base");
        // Those of the controls come with the rest the first assembly needs of that one (`InputArgumentsOfControls`), before it needs them.
        string add = isFirst ? "" : $$"""
            {{(assembly.GetName().Name == (profile ?? ProjectionProfile.Current).SourceAssembly("Controls") ? "" : "[global::System.Runtime.CompilerServices.ModuleInitializer]\n        ")}}internal static void Add()
                    {
                        {{(own.Length == 0 ? "" : $"global::FerroUI.DotNet.Interop.OwnAssemblies.Linked([{string.Join(", ", own.Select(static t => $"\"{t.FullName}\""))}]);")}}
                        {{offer ?? "if (!global::FerroUI.DotNet.Interop.FerroNative.IsLinked)"}} global::{{p.Source.RootNamespace}}.FerroObjects.Add(&Of, typeof({{name}}));
                    }
            """;
        return $$"""
            // <auto-generated/>
            #pragma warning disable
            {{ClassMapEmitter.Emit(assembly, ferro, linked, format, binder.MadeByNet, binder.Written, t => IsMade(t) ? $"new {format(t)}()" : null, p)}}
            namespace {{p.Target.GeneratedNamespace}}
            {
                internal static unsafe class {{name}}
                {
                    {{add}}

                    {{(offer == null ? $"private static global::System.ReadOnlySpan<long> Numbers => [{numbers}];" : $"private static readonly long[] Numbers = Known();\n\n        private static long[] Known()\n        {{\n            {offer}\n            return [{numbers}];\n        }}")}}

                    /// <summary>What makes the objects of a class: they are in groups, so that a program compiles those it has objects of.</summary>
                    {{(isFirst ? "internal" : "private")}} static global::System.Func<global::{{p.Source.BaseObjectFullName}}>? Of(long type) => global::System.MemoryExtensions.IndexOf<long>(Numbers, type) switch
                    {
                        < 0 => null,
            {{string.Concat(classes.Chunk(Group).Select(static (_, at) => $"            < {(at + 1) * Group} and var one => Of{at}(one),\n"))}}            _ => null,
                    };

            {{string.Concat(classes.Chunk(Group).Select((group, at) => $$"""
                    private static global::System.Func<global::{{p.Source.BaseObjectFullName}}>? Of{{at}}(int one) => one switch
                    {
            {{string.Concat(group.Select((t, place) => $"            {at * Group + place} => static () => new {format(t)}(),\n"))}}            _ => null,
                    };

            """))}}    }
            }

            """;
    }

    internal static bool IsObject(Type type)
    {
        for (var above = type.BaseType; above != null; above = above.BaseType) if (above.FullName == ProjectionProfile.Current.Source.BaseObjectFullName) return true;
        return false;
    }

    /// <summary>Geometries and transforms: FerroUI makes those of its shapes.</summary>
    private static bool IsMedia(Type type)
    {
        for (var above = type.BaseType; above != null; above = above.BaseType) if (above.FullName == ProjectionProfile.Current.Source.Namespace("Media.Geometry") || above.FullName == ProjectionProfile.Current.Source.Namespace("Media.Transform")) return true;
        return false;
    }

    private static string? Body(Type type, Type owner, string line, Match idleBody, AbiBinder binder, AbiModel model, Func<Type, string> format, BindTable table)
    {
        var head = line[..idleBody.Index];
        var start = head.Replace("        ", "        unsafe ");
        if (head.EndsWith(')'))
        {
            var method = type.GetMethods(Own).FirstOrDefault(m => !m.IsGenericMethod && head.Contains($" {m.Name}(", StringComparison.Ordinal) && Takes(head, m, format));
            if (method is null || table.Idle.Contains(AbiBinder.KeyOf(type, method.Name, method.GetParameters()))) return null;
            var called = binder.Method(owner, method) ?? (method.GetParameters().Length == 0 ? List(type, method.Name, method.ReturnType, binder, model) : null);
            if (called is null && Environment.GetEnvironmentVariable("ELEMENT_WHY") != null) Console.WriteLine($"why {type.Name}.{method.Name}: {binder.Why}");
            // What does something, or says whether it did, may run handlers.
            if (called is null) return null;
            var body = method.ReturnType.FullName is "System.Void" or "System.Boolean" && !method.IsStatic ? Entered(called) : Flushed(called);
            return $"{start} {binder.Unless(type, method, body)}";
        }
        var property = type.GetProperties(Own).FirstOrDefault(p => head.EndsWith(" " + p.Name, StringComparison.Ordinal));
        // An internal one is there where it is asked for (`internals`).
        bool isSet = property?.SetMethod is { } set && !set.IsPrivate && (!set.IsAssembly || idleBody.Value.Contains("set;", StringComparison.Ordinal));
        // One that is a property of .NET's store has its value there.
        bool isStored = isSet && type.GetField(property!.Name + "Property", Own | BindingFlags.FlattenHierarchy) != null;
        if (property?.GetMethod is null || isStored || table.Idle.Contains($"{type.FullName}.{property.Name}")) return null;
        // What a peer always says is a constant in the official code, and the same one in FerroUI: it needs no call.
        if (AbiBinder.IsPeer(type) && idleBody.Value.Trim() is ("{ get => true; }" or "{ get => false; }")) return null;
        var read = binder.Getter(owner, property) ?? List(type, property.Name, property.PropertyType, binder, model);
        var write = isSet ? binder.Setter(owner, property) : "";
        if (isSet && owner == type && Environment.GetEnvironmentVariable("ELEMENT_WHY") != null) Console.WriteLine($"set {type.Name}.{property.Name}: {(read is null || write is null ? binder.Why : "bound")}");
        if (read is null || write is null) return null;
        var (known, given) = Kept(type, property, read, write, table);
        // What an object keeps may be what others are made of: a style with another selector is one for other elements.
        return $"{start} {{ get {Flushed(known)} {(isSet ? $"set {(given == write ? Flushed(write) : Entered(given))} " : "")}}}";
    }

    /// <summary>A member that gives one object has a place for it (<c>kept</c>), as what a template reads of a control has, which keeps it for those who listen
    /// to it. What is set is that object from then on, once FerroUI has taken it.</summary>
    internal static (string Read, string Write) Kept(Type type, PropertyInfo property, string read, string write, BindTable table)
    {
        if ((table.Kept.GetValueOrDefault($"{type.FullName}.{property.Name}") ?? (property.PropertyType.Name.EndsWith("TemplateSettings", StringComparison.Ordinal) ? "field" : null)) is not { } place) return (read, write);
        read = $"{{ if ({place} is {{ }} __kept) return __kept; {read[2..].Replace("return ", $"return {place} = ")}";
        return (read, write.Length == 0 ? write : $"{write[..^2]} {place} = value; }}");
    }

    /// <summary>What .NET has sent before arrives before the call. It changes no cell of an object: what waits has an effect on a layout or a drawing only.</summary>
    private static string Flushed(string body)
        => body.StartsWith("{ ", StringComparison.Ordinal) && !body.Contains("TakeIfPending", StringComparison.Ordinal) && !body.Contains(".FerroCells.", StringComparison.Ordinal) ? "{ " + Flush + body[2..] : body;

    /// <summary>A handler that throws below the call throws to who made it. Nothing is thrown through a call of FerroUI, so one call needs no <c>finally</c>.</summary>
    internal static string Entered(string body)
    {
        const string Bridge = "global::FerroUI.DotNet.Interop.FerroElementBridge.";
        var calls = OneCall().Matches(body);
        return calls.Count == 1 && !Again().IsMatch(body)
            ? body.Replace(Flush, "").Replace(calls[0].Value, $"{{ {Bridge}Enter(); int __status = {calls[0].Groups[2].Value}; {Bridge}Leave(); {calls[0].Groups[1].Value}(__status); }}")
            : $"{{ {Bridge}Enter(); try {body} finally {{ {Bridge}Leave(); }} }}";
    }

    /// <summary>A function of the C ABI whose status is checked, with arguments that call nothing else.</summary>
    [GeneratedRegex(@"(FerroAbi\.Check\w*)\((FerroAbi\.\w+\((?:HandleOf\([^()]*\)|(?!\w\()[^;])*?\))\);")]
    private static partial Regex OneCall();
    /// <summary>A place that may be passed more than once.</summary>
    [GeneratedRegex(@"\b(?:for|foreach|while|goto)\b")]
    private static partial Regex Again();

    private static bool Takes(string head, MethodInfo m, Func<Type, string> format)
    {
        // The annotations of nullable references are no part of a type.
        head = head.Replace("?", "", StringComparison.Ordinal);
        int from = head.IndexOf($" {m.Name}(", StringComparison.Ordinal) + m.Name.Length + 2;
        foreach (var p in m.GetParameters())
        {
            int at = head.IndexOf(format(p.ParameterType.IsByRef ? p.ParameterType.GetElementType()! : p.ParameterType) + " ", from, StringComparison.Ordinal);
            if (at < 0) return false;
            from = at + 1;
        }
        var rest = head[from..];
        return m.GetParameters().Length == 0 ? head.EndsWith("()", StringComparison.Ordinal) : rest.Count(static c => c == ',') == Commas(rest);
    }

    /// <summary>The commas of a text that are inside the arguments of a generic type.</summary>
    private static int Commas(string text)
    {
        int depth = 0, inside = 0;
        foreach (var c in text)
        {
            if (c == '<') depth++;
            else if (c == '>') depth--;
            else if (c == ',' && depth > 0) inside++;
        }
        return inside;
    }

    /// <summary>A member that gives elements, as FerroUI has it.</summary>
    private static string? List(Type type, string name, Type returns, AbiBinder binder, AbiModel model)
        => AbiModel.Snake(name) is var snake && model.Members.GetValueOrDefault(binder.FormOf(type).Type!.Path)?.FirstOrDefault(i => i.Function != null && i.Receiver != null && i.Name == snake)?.Function is { } function ? binder.Elements(function, returns) : null;

    [GeneratedRegex(@"DirectProperty<[^,]*, (.*)> (\w+)Property = .*?(?:RegisterDirect<.*?>\(""\w+"", |\.AddOwner<.*?>\()static _ => (.*?), null")] private static partial Regex DirectField();
    [GeneratedRegex(@" (\w+)Property = .*RegisterDirect<.*, (static \(o, v\) => o\.\w+ = v)")] private static partial Regex DirectSetter();
    [GeneratedRegex(@"^(.* )(\w+) \{ get => GetValue\(\2Property\); (protected |private protected |internal )?set => SetValue\(\2Property, value\); \}")] private static partial Regex DirectSet();
    [GeneratedRegex(@"^(.* )(\w+) \{ get => GetValue\(\2Property\); \}$")] private static partial Regex DirectGet();
    [GeneratedRegex(@"^        public event global::System\.EventHandler(?:<.*>)?\?? (\w+);$")] private static partial Regex PlainEvent();
    [GeneratedRegex(@"^(        protected (?:internal )?virtual void On(\w+)\((?:object\?? (\w+), )?[^,()]* e\) )\{ \}$")] private static partial Regex Raiser();
    [GeneratedRegex(@"^    public (?:abstract |sealed |unsafe )*partial class (\w+)")] private static partial Regex ClassPattern();
    [GeneratedRegex(@"^        public (?:abstract |sealed |unsafe )*partial class (\w+)")] private static partial Regex InnerPattern();
    [GeneratedRegex(@" (?:\{ (?:\w+ = default!; )*return default!; \}|\{ \}|\{ get; (?:set; )?\}(?: = [^;]*;)?|\{ get => (?:default!|-?\d+|true|false); \}|\{ get => \[\]; \})\s*$")] private static partial Regex Idle();
}
