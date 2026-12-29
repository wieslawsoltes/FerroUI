using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Text;

namespace FerroUI.DotNet.Generator;

/// <summary>
/// Emits complete C# partial type definitions from reference metadata,
/// automatically wired to FerroUI's C ABI IDs and merged
/// cleanly with the handcrafted FerroUI Runtime Kernel.
/// </summary>
internal sealed partial class ShimEmitter
{
    private static readonly HashSet<string> Keywords = new(StringComparer.Ordinal)
    {
        "abstract","as","base","bool","break","byte","case","catch","char","checked","class","const",
        "continue","decimal","default","delegate","do","double","else","enum","event","explicit","extern",
        "false","finally","fixed","float","for","foreach","goto","if","implicit","in","int","interface",
        "internal","is","lock","long","namespace","new","null","object","operator","out","override",
        "params","private","protected","public","readonly","ref","return","sbyte","sealed","short",
        "sizeof","stackalloc","static","string","struct","switch","this","throw","true","try","typeof",
        "uint","ulong","unchecked","unsafe","ushort","using","virtual","void","volatile","while"
    };

    private static readonly Dictionary<string, string> Operators = new(StringComparer.Ordinal)
    {
        ["op_Equality"] = "==",
        ["op_Inequality"] = "!=",
        ["op_Addition"] = "+",
        ["op_Subtraction"] = "-",
        ["op_Multiply"] = "*",
        ["op_Division"] = "/",
        ["op_Modulus"] = "%",
        ["op_UnaryPlus"] = "+",
        ["op_UnaryNegation"] = "-",
        ["op_LogicalNot"] = "!",
        ["op_OnesComplement"] = "~",
        ["op_Increment"] = "++",
        ["op_Decrement"] = "--",
        ["op_True"] = "true",
        ["op_False"] = "false",
        ["op_LessThan"] = "<",
        ["op_GreaterThan"] = ">",
        ["op_LessThanOrEqual"] = "<=",
        ["op_GreaterThanOrEqual"] = ">=",
        ["op_BitwiseAnd"] = "&",
        ["op_BitwiseOr"] = "|",
        ["op_ExclusiveOr"] = "^",
        ["op_LeftShift"] = "<<",
        ["op_RightShift"] = ">>",
        ["op_UnsignedRightShift"] = ">>>",
    };

    private readonly FerroApiModel _ferro;
    private readonly RuntimeKernelIndex _kernel;
    private readonly string _asmName;
    private readonly ProjectionProfile _profile;

    public int EmittedTypes { get; private set; }
    public int EmittedMembers { get; private set; }

    private readonly PropertyFacts _facts;

    /// <summary>Writes members as calls of the C ABI, or null where the API model is not given.</summary>
    public AbiBinder? Binder { get; private set; }

    public void Bind(AbiBinder binder) => (Binder, binder.Refuses, binder.Writes) = (binder, _plain.Exception, t => t.Assembly.GetName().Name == _asmName && IsBound(t));

    /// <summary>Whether the members of a type are calls of the C ABI: a struct with the layout of C that nobody wrote by hand.</summary>
    private string Missing(Type owner, string member, string body)
    {
        if (Binder is { } binder && IsBound(owner)) binder.Unbound.Add($"{owner.FullName}.{member}: {binder.Why}");
        return body;
    }

    private bool IsBound(Type t) => Binder is { } binder && (binder.IsOwned(t) || binder.HasLayout(t) && !_kernel.DeclaredTypes.Contains(GetTypeKey(t)));

    /// <summary>Whether FerroUI is asked by the members of a class that has its properties in .NET: a peer of a control, or an object of the media.</summary>
    private bool IsAsked(Type t) => AbiBinder.IsPeer(t) || _table.Asked.Contains(t.FullName ?? "") || _table.Views.ContainsKey(t.FullName ?? "");

    /// <summary>Whether a static class is one FerroUI has too: its members are calls where they can be.</summary>
    private bool IsCalled(Type t) => t is { IsAbstract: true, IsSealed: true } && Binder?.FormOf(t).Type != null;

    /// <summary>Whether FerroUI has the algorithm of a converter (<c>converting</c>), which is no object there: its static members are calls as those of a static class.</summary>
    private bool IsConverter(Type t) => Binder != null && _table.Converting.ContainsKey(t.FullName ?? "");

    private readonly BindTable _table;
    private readonly PlainCode _plain;

    /// <summary>The code of a member that says something of the public API in other words, and how many have it.</summary>
    private string? Plain(Type owner, MethodBase m)
    {
        // The classes of the property system do their work in FerroUI: what their official code says goes for what they make only, and for a property
        // that is one of the base class for more callers.
        // A bound one has a function for each member but those that call another one of the same name with more. Members of a known one may call others too.
        if (_plain.Body(m) is not { } body || !IsLeft(m) && (IsBound(owner) && !Binder!.IsKnown(owner) && !body.StartsWith($"=> this.{m.Name}(", StringComparison.Ordinal) || IsBaseObject(owner) && !Makers.Contains(m.Name) && !Shows(owner, m) && !IsAsked(owner) && !IsSaid(owner, m))) return null;
        PlainMembers++;
        return Official(body);
    }

    /// <summary>The members of elements that say which peer they have, and which containers.</summary>
    private static readonly HashSet<string> Makers = ["OnCreateAutomationPeer", "CreateContainerForItemOverride", "NeedsContainerOverride"];

    /// <summary>Whether a member is the accessor of a property that has the name of one of the base class.</summary>
    private static bool Shows(Type owner, MethodBase m) => m is { IsSpecialName: true, IsStatic: false, IsVirtual: false } && m.Name[..4] is "get_" or "set_"
        && owner.BaseType?.GetProperties(BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance).Any(p => p.Name == m.Name[4..]) == true;

    public int PlainMembers { get; private set; }

    /// <summary>Stands in a body that is read from the code of the official assembly until the lines with one are counted.</summary>
    private const string Mark = "\u0001";
    private static string Official(string body) => body.Insert(body[0] == '=' ? 2 : 1, Mark);

    /// <summary>How many lines are written from the code of the official assembly, and not from the model of the C ABI or from what the API says:
    /// the bodies that are read there (<see cref="PlainCode"/>), and the members without code that only their class sees. `scripts/dotnet_pulled.py` holds the number.</summary>
    public int OfficialLines { get; private set; }

    /// <summary>The members of a type without code that nobody else sees, which are written because a source has them.</summary>
    private int Hidden(Type t)
    {
        const BindingFlags All = BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance | BindingFlags.Static | BindingFlags.DeclaredOnly;
        static bool Sees(MethodBase? m) => m is { IsPublic: true } or { IsFamily: true } or { IsFamilyOrAssembly: true };
        bool IsSeen(string name) => !IsInternal(t) && !IsPrivate(t) && t.GetMember(name, All).Any(m => m switch
        {
            FieldInfo f => f.IsPublic || f.IsFamily || f.IsFamilyOrAssembly,
            PropertyInfo p => Sees(p.GetMethod) || Sees(p.SetMethod),
            EventInfo e => Sees(e.AddMethod),
            _ => false,
        });
        return MembersOf(t).Count(one => one.Code.Length == 0 && _kernel.Declarations.Contains(one.Key) && !IsSeen(one.Key[(one.Key.LastIndexOf(':') + 1)..]));
    }

    /// <summary>Members whose official code does more than the API says: what is written for them is a guess.</summary>
    public List<string> Guessed { get; } = [];
    private void Guess(Type owner, string member) => Guessed.Add($"{GetTypeKey(owner)}\t{member}");
    private string? Unknown(Type owner, MethodInfo m) { if (!IsBound(owner)) Guess(owner, Signature(m)); return null; }
    private static string Signature(MethodBase m) => $"{(m.IsConstructor ? "new" : m.Name)}({string.Join(",", m.GetParameters().Select(static p => StripArity((p.ParameterType.Name == "Nullable`1" ? p.ParameterType.GetGenericArguments()[0] : p.ParameterType).Name.TrimEnd('&'))))})";

    public ShimEmitter(string asmName, FerroApiModel ferro, RuntimeKernelIndex kernel, PropertyFacts facts, BindTable table, ProjectionProfile? profile = null)
    {
        _table = table;
        _plain = new PlainCode(FormatType, Esc, FormatLiteral, KeepsFields, m => IsMemberVisible(m) || IsPrivate(m.DeclaringType!) && IsThere(m), IsPresent, IsThere, IsNamed, Names);
        _facts = facts;
        _asmName = asmName;
        _ferro = ferro;
        _kernel = kernel;
        _profile = profile ?? ProjectionProfile.Current;
    }

    public string EmitAssemblyAttributes(Assembly asm, IReadOnlyList<string> forwardedTypes)
    {
        var sb = new StringBuilder();
        sb.AppendLine("// <auto-generated>");
        sb.AppendLine($"// Generated by FerroUI.DotNet.Generator for {_profile.MapAssemblyToTarget(_asmName)}.");
        sb.AppendLine("// </auto-generated>");
        sb.AppendLine("#pragma warning disable");
        sb.AppendLine();

        foreach (var ca in SafeCustomAttributes(asm))
        {
            var fn = ca.AttributeType.FullName;
            // The assembly of the proxies of a test sees what it sees in the original: a test stands in for an internal interface.
            if (fn == _profile.Source.Namespace("Metadata.XmlnsDefinitionAttribute") || fn == _profile.Source.Namespace("Metadata.XmlnsPrefixAttribute")
                || fn is "System.Runtime.CompilerServices.InternalsVisibleToAttribute" && ca.ConstructorArguments[0].Value is string friend && friend.StartsWith("DynamicProxyGenAssembly2,"))
            {
                var args = string.Join(", ", ca.ConstructorArguments.Select(FormatAttrArg));
                sb.AppendLine($"[assembly: global::{fn}({args})]");
            }
        }

        var suffix = _profile.SuffixOfSourceAssembly(_asmName);
        if (suffix == "Dialogs")
        {
            var dialogsXmlns = $"[assembly: global::{_profile.Source.Namespace("Metadata.XmlnsDefinitionAttribute")}(\"{_profile.Source.XmlNamespace}\", \"{_profile.Source.Namespace("Dialogs")}\")]";
            if (!sb.ToString().Contains(dialogsXmlns, StringComparison.Ordinal))
                sb.AppendLine(dialogsXmlns);
        }
        var friends = _profile.Assemblies
            .Where(static s => !string.IsNullOrEmpty(s))
            .Select(_profile.TargetAssembly)
            .Concat(_profile.Target.ExtraFriendAssemblies.Select(_profile.TargetAssembly))
            .Concat([$"{_profile.Target.SupportPrefix}.Backends", $"{_profile.Target.SupportPrefix}.Themes.Extras", $"{_profile.Target.SupportPrefix}.Crates"])
            .ToArray();
        var targetAsmName = _profile.MapAssemblyToTarget(_asmName);
        var hasKey = !string.IsNullOrWhiteSpace(_profile.Target.SigningKey);
        foreach (var f in suffix is "Base" or "Controls" or "Markup.Xaml" ? friends.Concat(_table.Tests) : friends)
        {
            if (f != targetAsmName && suffix != "Remote.Protocol")
            {
                if (hasKey)
                    sb.AppendLine($"[assembly: global::System.Runtime.CompilerServices.InternalsVisibleTo(\"{f}, PublicKey=\" + global::{_profile.Target.InteropNamespace}.{_profile.Target.PublicKeysClass}.{_profile.Target.PublicKeyConst})]");
                else
                    sb.AppendLine($"[assembly: global::System.Runtime.CompilerServices.InternalsVisibleTo(\"{f}\")]");
            }
        }

        foreach (var fwd in forwardedTypes)
        {
            sb.AppendLine($"[assembly: global::System.Runtime.CompilerServices.TypeForwardedTo(typeof(global::{fwd}))]");
        }

        return sb.ToString();
    }

    /// <summary>The namespace of the functions an assembly calls: each has its own.</summary>
    public static string AbiSpace(string assembly, ProjectionProfile? profile = null) => $"{(profile ?? ProjectionProfile.Current).Target.AbiNamespacePrefix}." + assembly.Replace('.', '_');

    public string EmitAssemblyTypes(Assembly asm)
    {
        var types = EmitTypes(asm);
        OfficialLines = types.Split('\n').Count(static line => line.Contains(Mark, StringComparison.Ordinal)) + _types.Where(t => _kernel.DeclaredHere.Contains(GetTypeKey(t))).Sum(Hidden);
        types = types.Replace(Mark, "");
        if (OfficialLines > 0) types = types.Insert(types.IndexOf("// </auto-generated>", StringComparison.Ordinal), $"// Written from the code of the official assembly: {OfficialLines} lines.\n");
        return Binder is { Used.Count: > 0 } ? types.Replace("#pragma warning disable\n", $"#pragma warning disable\nusing FerroAbi = global::{AbiSpace(_profile.MapAssemblyToTarget(_asmName), _profile)}.FerroAbi;\n{(Binder.HasMaths ? $"using FerroMath = global::{AbiSpace(_profile.MapAssemblyToTarget(_asmName), _profile)}.FerroMath;\n" : "")}using FerroBound = global::FerroUI.DotNet.Interop.FerroBound;\nusing GC = global::System.GC;\n") : types;
    }

    private string EmitTypes(Assembly asm)
    {
        var sb = new StringBuilder(262144);
        sb.AppendLine("// <auto-generated>");
        sb.AppendLine($"// Generated by FerroUI.DotNet.Generator for {_profile.MapAssemblyToTarget(_asmName)}.");
        sb.AppendLine("// </auto-generated>");
        sb.AppendLine("#nullable enable annotations");
        sb.AppendLine("#pragma warning disable");
        sb.AppendLine();

        Type[] allTypes;
        try { allTypes = asm.GetTypes(); }
        catch (ReflectionTypeLoadException ex) { allTypes = ex.Types.Where(t => t != null).ToArray()!; }

        FindPresent(allTypes);
        var topLevel = allTypes
            .Where(t => !t.IsNested && (IsWritten(t) || _absent.Contains(t)) && !IsCompilerGenerated(t))
            .Where(t => t.Namespace?.StartsWith(_profile.Source.CompiledXamlNamespace, StringComparison.Ordinal) != true)
            .OrderBy(t => t.Namespace ?? "", StringComparer.Ordinal)
            .ThenBy(t => t.Name, StringComparer.Ordinal)
            .GroupBy(t => t.Namespace ?? "", StringComparer.Ordinal);

        foreach (var group in topLevel)
        {
            bool hasNs = !string.IsNullOrEmpty(group.Key);
            int start = sb.Length;
            if (hasNs)
            {
                sb.AppendLine($"namespace {group.Key}");
                sb.AppendLine("{");
            }
            int empty = sb.Length;
            string indent = hasNs ? "    " : "";
            foreach (var t in group)
            {
                if (_absent.Contains(t))
                {
                    EmitPart(sb, t, indent);
                    continue;
                }
                int before = Unsure.Count;
                if (!Certainly(sb, IsInternal(t), () => EmitType(sb, t, indent)))
                {
                    LeftOut.Add((GetTypeKey(t), Unsure.Skip(before).First()));
                    EmitPart(sb, t, indent);
                }
                if (_table.Backed.TryGetValue(t.FullName ?? "", out var backed)) EmitBacked(sb, t, backed, indent);
                if (_table.Recorded.TryGetValue(t.FullName ?? "", out var recorded)) EmitRecorded(sb, t, recorded, indent);
                if (_table.Services.TryGetValue(t.FullName ?? "", out var service)) EmitService(sb, t, service, indent);
            }
            // A source has all of what is in it.
            if (sb.Length == empty) sb.Length = start;
            else if (hasNs)
            {
                sb.AppendLine("}");
                sb.AppendLine();
            }
        }

        return sb.ToString();
    }

    /// <summary>Tells the platform a window has in .NET each value of an attached property: FerroUI tells its own ones.</summary>
    private string Told(Type t, string[] one)
    {
        var to = t.Assembly.GetType(one[1]) ?? throw new InvalidDataException($"told: there is no {one[1]}");
        var ways = to.GetInterfaces().Any(static of => of.Name == "ITopLevelImpl") ? "" : $"?.TryGetFeature(typeof({FormatType(to)}))";
        return $"{one[0]}Property.Changed.AddClassHandler<global::{_profile.Source.Namespace("Controls.TopLevel")}>(static (window, change) => (window.PlatformImpl{ways} as {FormatType(to)})?.{one[2]}(change.GetNewValue<{TypeOf(to.GetMethod(one[2])!.GetParameters()[0])}>())); ";
    }

    /// <summary>The platform in .NET a class of windows is given (`heard` in `bind.json`), and what a window does with it beside hearing it.</summary>
    private bool IsHeard(Type t, out string by, out string more)
    {
        var known = _table.Heard.GetValueOrDefault(t.FullName ?? "", "").Split(' ', 2);
        (by, more) = (known[0], known is [_, var does] ? does : "");
        return by.Length > 0;
    }

    /// <summary>Has FerroUI's window hear what its platform in .NET says: each callback of the platform there is a method for.</summary>
    private string Hear(Type t, string by, string more)
    {
        var platform = t.Assembly.GetType(by) ?? throw new InvalidDataException($"heard: there is no {by}");
        var says = new StringBuilder();
        foreach (var callback in platform.GetProperties().Where(static p => p.SetMethod != null && p.PropertyType.GetMethod("Invoke") != null))
            if (Binder!.Handler(t, callback) is { } hears) says.Append($" platform.{callback.Name} = {hears};");
            else Binder.Unbound.Add($"{by}.{callback.Name}: {Binder.Why}");
        return $"internal unsafe void Hear({FormatType(platform)} platform) {{{says}{(more.Length > 0 ? $" {more};" : "")} }}";
    }

    /// <summary>The members of the interface of a platform that have a window hear one. A program that has no such platform calls nobody there, and what a window
    /// hears of one, its clipboards among it, is not in the program. No class can implement the one that does it: one made by a library for tests would
    /// implement a virtual one with nothing.</summary>
    private IEnumerable<string> HeardOf(Type t)
        => from known in t.IsInterface ? _table.Heard : [] where known.Value.Split(' ')[0] == t.FullName
           let hears = $"void HeardBy{known.Key.Split('.')[^1]}("
           let window = $"{FormatType(t.Assembly.GetType(known.Key)!)} window)"
           from member in new[] { $"private {hears}{window} => window.Hear(this);", $"internal static {hears}{FormatType(t)}? platform, {window} => platform?.HeardBy{known.Key.Split('.')[^1]}(window);" }
           select member;

    /// <summary>The member of an abstract class that raises one of its events: `RaiseChanged` for `Changed`, `RequestReset` for `ResetRequested`.</summary>
    private static string? RaiserOf(Type t, string name)
        => new[] { "Raise" + name, "On" + name, name.EndsWith("Requested", StringComparison.Ordinal) ? "Request" + name[..^"Requested".Length] : name }
            .FirstOrDefault(known => t.GetMethod(known, BindingFlags.NonPublic | BindingFlags.Instance | BindingFlags.DeclaredOnly, []) is { IsFamily: true });

    /// <summary>What a constructor of a window of .NET does with the platform it is given (<c>heard</c>): the class that has the platform keeps it, and FerroUI
    /// is told what it says. One that takes more is the same.</summary>
    private string? Heard(Type t, ConstructorInfo c)
    {
        if (!IsHeard(t, out var by, out _) || c.GetParameters() is not [{ } given, .. var more] || given.ParameterType.FullName != by) return null;
        var platform = Esc(given.Name!);
        return more.Length > 0 ? $" : this({platform}) {{ }}" : $"{FormatCarryingBaseCall(t.BaseType!, c)} {{ {(PlatformOf(t) is { } own ? $"{own.Name} = {platform}; " : "")}{FormatType(given.ParameterType)}.HeardBy{t.Name}({platform}, this); }}";
    }

    /// <summary>The property of a window that keeps its platform; those of the classes below show it.</summary>
    private PropertyInfo? PlatformOf(Type t)
        => IsHeard(t, out var by, out _) ? t.GetProperties(BindingFlags.Public | BindingFlags.Instance | BindingFlags.DeclaredOnly).FirstOrDefault(p => p.PropertyType.FullName == by && p.SetMethod != null) : null;

    /// <summary>The class behind an abstract class or an interface: it owns the object of FerroUI and asks it for what that leaves open.</summary>
    private void EmitBacked(StringBuilder sb, Type t, string name, string indent)
    {
        string overrides = t.IsInterface ? "public" : "public override";
        string inner = indent + "    ", key = t.Namespace + "." + name;
        bool isOwned = Binder!.IsOwned(t);
        var also = _table.Also.TryGetValue(t.FullName ?? "", out var other) ? t.Assembly.GetType(other) ?? throw new InvalidDataException($"also: there is no {other}") : null;
        sb.AppendLine($"{indent}internal sealed unsafe partial class {name} : {FormatType(t)}{(also is null ? "" : ", " + FormatType(also))}{(isOwned ? "" : ", global::FerroUI.DotNet.Interop.IFerroOwned")}").AppendLine($"{indent}{{");
        // The abstract class may own the object itself.
        if (isOwned) sb.AppendLine($"{inner}internal {name}(ulong ferro) : base(ferro) {{ }}");
        else
        {
            sb.AppendLine($"{inner}internal readonly global::FerroUI.DotNet.Interop.FerroOwned _ferro;");
            // The abstract class has the events: FerroUI raises them by the member that does.
            var raised = t.IsInterface ? [] : t.GetEvents(BindingFlags.Public | BindingFlags.Instance | BindingFlags.DeclaredOnly).Select(e => (Raises: RaiserOf(t, e.Name), By: Binder.Event(t, e))).Where(static e => e is { Raises: not null, By: not null }).ToArray();
            if (raised.Length > 0) sb.AppendLine($"{inner}private readonly global::FerroUI.DotNet.Interop.FerroEvent?[] _heard = new global::FerroUI.DotNet.Interop.FerroEvent?[{raised.Length}];");
            var hears = raised.Select((e, at) => $"{inner}    global::FerroUI.DotNet.Interop.FerroEvent.Of(ref _heard[{at}], this, ferro, &FerroAbi.{e.By}).Raised += (_, _) => {e.Raises}();\n");
            sb.AppendLine($"{inner}internal {name}(ulong ferro){(raised.Length == 0 ? " { _ferro = new(ferro); }" : $"\n{inner}{{\n{inner}    _ferro = new(ferro);\n{string.Concat(hears)}{inner}}}")}");
            sb.AppendLine($"{inner}internal ulong FerroHandle => _ferro.Handle;").AppendLine($"{inner}ulong global::FerroUI.DotNet.Interop.IFerroOwned.FerroHandle => FerroHandle;");
        }
        Type[] all = t.IsInterface ? [t, .. t.GetInterfaces()] : [t];
        string? Bound(Func<Type, string?> bind) => t.IsInterface ? Binder.Promised(t, bind) : bind(t);
        var measures = _table.Measured.TryGetValue(t.FullName ?? "", out var struct_) ? t.Assembly.GetType(struct_) : null;
        if (measures != null)
        {
            string of = FormatType(measures);
            sb.AppendLine($"{inner}private {of} _measures;").AppendLine($"{inner}private bool _isMeasured;");
            sb.AppendLine($"{inner}private ref readonly {of} Measures {{ get {{ if (!_isMeasured) Measure(); return ref _measures; }} }}");
            sb.AppendLine($"{inner}private void Measure() {Binder!.Measure(t, of)}");
        }
        foreach (var p in all.SelectMany(static of => of.GetProperties(BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance)).Where(p => p.GetMethod is { IsAbstract: true } get && (get.IsPublic || _table.Internals.Contains($"{t.FullName}.{get.Name}")) && !_kernel.ExplicitMembers.Contains($"{key}::P:{p.Name}") && !all.SelectMany(Answered).Any(one => one.Of == p)))
            if (_table.Kept.GetValueOrDefault($"{t.FullName}.{p.Name}") == BindTable.Given) sb.AppendLine($"{inner}{overrides} {FormatType(p.PropertyType)} {Esc(p.Name)} {{ get; init; }}");
            else if (measures?.GetProperties().FirstOrDefault(m => m.PropertyType == p.PropertyType && (m.Name.Equals(p.Name, StringComparison.OrdinalIgnoreCase) || m.Name == "Text" + p.Name)) is { } measured)
                sb.AppendLine($"{inner}{overrides} {FormatType(p.PropertyType)} {Esc(p.Name)} => Measures.{measured.Name};");
            else if (Bound(of => Binder.Getter(of, p)) is { } reads)
            {
                string? writes = p.SetMethod is { IsAbstract: true, IsPublic: true } ? Bound(of => Binder.Setter(of, p)) : "";
                if (writes is null) Binder.Unbound.Add($"{t.FullName}.{p.Name}: {Binder.Why}");
                if (string.IsNullOrEmpty(writes)) (reads, _) = ElementBinder.Kept(t, p, reads, "", _table);
                // What an interface has for its assembly alone is answered for the interface.
                sb.AppendLine($"{inner}{(p.GetMethod!.IsPublic ? overrides + " " : t.IsInterface ? "" : "internal override ")}{FormatType(p.PropertyType)} {(t.IsInterface && !p.GetMethod.IsPublic ? FormatType(p.DeclaringType!) + "." : "")}{Esc(p.Name)} {{ get {reads}{(string.IsNullOrEmpty(writes) ? "" : " set " + writes)} }}");
            }
            else Binder.Unbound.Add($"{t.FullName}.{p.Name}: {Binder.Why}");
        // An interface has no member that raises its events: FerroUI does.
        foreach (var e in t.IsInterface ? all.SelectMany(static of => of.GetEvents(BindingFlags.Public | BindingFlags.Instance)).Where(e => !_kernel.ExplicitMembers.Contains($"{key}::E:{e.Name}")) : [])
            if (e.EventHandlerType!.FullName == "System.EventHandler" && Binder.Event(e.DeclaringType!, e) is { } tells) sb.Append(Heard(e.Name, FormatType(e.EventHandlerType), "public", tells, "Raised", inner));
            else Guess(t, e.Name);
        // What an interface has an answer for of its own, FerroUI answers for its object where it has the member.
        foreach (var p in all.Where(static of => of.IsInterface).SelectMany(static of => of.GetProperties(BindingFlags.Public | BindingFlags.Instance)).Where(p => p is { GetMethod: { IsVirtual: true, IsAbstract: false }, SetMethod: null } && !_kernel.ExplicitMembers.Contains($"{key}::P:{p.Name}")))
            if (Bound(of => Binder.Getter(of, p)) is { } answers && answers.Contains("FerroAbi.", StringComparison.Ordinal)) sb.AppendLine($"{inner}{overrides} {FormatType(p.PropertyType)} {Esc(p.Name)} {{ get {answers} }}");
        foreach (var m in all.SelectMany(static of => of.GetMethods(BindingFlags.Public | BindingFlags.Instance)).Where(m => m.IsAbstract && !m.IsSpecialName && !_kernel.ExplicitMembers.Any(known => known.StartsWith($"{key}::M:{m.Name}`", StringComparison.Ordinal))))
            if (Bound(of => Binder.Method(of, m)) is { } asks) sb.AppendLine($"{inner}{overrides} {FormatType(m.ReturnType)} {Esc(m.Name)}({FormatParameters(m.GetParameters(), includeDefaults: false)}) {asks}");
            else Binder.Unbound.Add($"{t.FullName}.{m.Name}: {Binder.Why}");
        // What the abstract class does itself, FerroUI does for its own object where it has the member.
        foreach (var m in t.GetMethods(BindingFlags.Public | BindingFlags.Instance | BindingFlags.DeclaredOnly).Where(m => !t.IsInterface && m is { IsVirtual: true, IsAbstract: false, IsFinal: false, IsSpecialName: false } && !_kernel.ExplicitMembers.Any(known => known.StartsWith($"{key}::M:{m.Name}`", StringComparison.Ordinal))))
            if (Bound(of => Binder.Method(of, m)) is { } does && does.Contains("FerroAbi.", StringComparison.Ordinal)) sb.AppendLine($"{inner}{overrides} {FormatType(m.ReturnType)} {Esc(m.Name)}({FormatParameters(m.GetParameters(), includeDefaults: false)}) {does}");
        foreach (var m in also?.GetMethods().Where(m => m is { IsAbstract: true, IsSpecialName: false } && !all.SelectMany(static of => of.GetMethods()).Any(own => own.Name == m.Name && own.ReturnType == m.ReturnType && own.GetParameters().Select(static p => p.ParameterType).SequenceEqual(m.GetParameters().Select(static p => p.ParameterType)))) ?? [])
            if (Binder.Net(also!, m) is { } says) sb.AppendLine($"{inner}{FormatType(m.ReturnType)} {FormatType(also!)}.{Esc(m.Name)}({FormatParameters(m.GetParameters(), includeDefaults: false)}) {says}");
            else Binder.Unbound.Add($"{also!.FullName}.{m.Name}: no body in net");
        sb.AppendLine($"{indent}}}");
    }

    /// <summary>What an interface answers itself for one it extends, so that a class of it need not.</summary>
    private IEnumerable<(PropertyInfo Property, PropertyInfo Of, string Body)> Answered(Type t)
        => from p in t.IsInterface ? t.GetProperties(BindingFlags.NonPublic | BindingFlags.Instance | BindingFlags.DeclaredOnly) : []
           where p.GetMethod is { IsAbstract: false }
           from extended in t.GetInterfaces()
           where p.Name.StartsWith(extended.FullName + ".", StringComparison.Ordinal)
           let of = extended.GetProperty(p.Name[(p.Name.LastIndexOf('.') + 1)..])
           let body = of is null ? null : _plain.Body(p.GetMethod!)
           where body != null
           select (p, of, body);

    private void EmitType(StringBuilder sb, Type t, string indent)
    {
        var typeKey = GetTypeKey(t);
        if (_kernel.LinkedTypes.Contains(typeKey))
        {
            EmitPart(sb, t, indent);
            return;
        }
        bool inKernel = _kernel.DeclaredTypes.Contains(typeKey);
        EmittedTypes++;

        // Enums
        if (t.IsEnum)
        {
            if (inKernel) return;
            EmitTypeAttributes(sb, t, indent, isEnum: true);
            var vis = GetTypeVisibility(t);
            var underlying = FormatType(t.GetEnumUnderlyingType());
            sb.AppendLine($"{indent}{vis} enum {Esc(t.Name)} : {underlying}");
            sb.AppendLine($"{indent}{{");
            foreach (var f in t.GetFields(BindingFlags.Public | BindingFlags.Static | BindingFlags.DeclaredOnly))
            {
                var raw = f.GetRawConstantValue();
                sb.AppendLine($"{indent}    {Esc(f.Name)} = unchecked(({underlying}){FormatLiteral(raw, t.GetEnumUnderlyingType())}),");
                EmittedMembers++;
            }
            sb.AppendLine($"{indent}}}");
            return;
        }

        // Delegates
        if (IsDelegate(t))
        {
            if (inKernel) return;
            EmitTypeAttributes(sb, t, indent, isEnum: false);
            var invoke = t.GetMethod("Invoke")!;
            var vis = GetTypeVisibility(t);
            var (ownParams, ownConstraints) = FormatOwnGenericParams(t, allowVariance: true);
            var ret = TypeOf(invoke.ReturnParameter);
            var pars = FormatParameters(invoke.GetParameters());
            var isUnsafe = invoke.GetParameters().Any(static p => IsPointerType(p.ParameterType)) || IsPointerType(invoke.ReturnType) ? " unsafe" : "";
            sb.AppendLine($"{indent}{vis}{isUnsafe} delegate {ret} {Esc(StripArity(t.Name))}{ownParams}({pars}){ownConstraints};");
            EmittedMembers++;
            return;
        }

        if (!inKernel && (EmitWalker(sb, t, indent) || EmitTextParts(sb, t, indent))) return;

        // Class / Struct / Interface
        bool isStatic = t.IsClass && t.IsAbstract && t.IsSealed;
        bool isStruct = t.IsValueType && !t.IsEnum;
        bool isInterface = t.IsInterface;
        bool isReadOnlyStruct = isStruct && HasAttr(t, "System.Runtime.CompilerServices.IsReadOnlyAttribute");
        bool isRefStruct = isStruct && HasAttr(t, "System.Runtime.CompilerServices.IsByRefLikeAttribute");

        EmitTypeAttributes(sb, t, indent, isEnum: false);

        var visibility = GetTypeVisibility(t);
        var mods = new List<string> { visibility };
        if (isStatic) mods.Add("static");
        else if (isStruct)
        {
            if (isReadOnlyStruct) mods.Add("readonly");
            if (isRefStruct) mods.Add("ref");
        }
        else if (!isInterface)
        {
            if (t.IsAbstract) mods.Add("abstract");
            else if (t.IsSealed) mods.Add("sealed");
        }
        bool bound = IsBound(t);
        if (NeedsUnsafe(t) || bound || _table.Recorded.GetValueOrDefault(t.FullName ?? "") == t.Name || EntryPoints(t).Length > 0 || FedFields(t).Length > 0 || t.GetMethods(BindingFlags.NonPublic | BindingFlags.Static | BindingFlags.DeclaredOnly).Any(m => Effect(t, m) != null) || t is { IsAbstract: true, IsSealed: true } || IsAsked(t) || IsConverter(t) || !isInterface && Binder!.HasOwn(t)) mods.Insert(mods.Contains("ref") ? mods.IndexOf("ref") : mods.Count, "unsafe");
        mods.Add("partial");
        bool isRecord = IsRecordHere(t);
        var kindKw = (isRecord ? "record " : "") + (isInterface ? "interface" : isStruct ? "struct" : "class");
        var (genParams, genConstraints) = FormatOwnGenericParams(t, allowVariance: isInterface);

        // Always emit full upstream base type, direct interfaces, and generic constraints on the
        // generated partial; handcrafted Runtime/*.cs partial declarations omit them to merge cleanly.
        var bases = new List<string>();
        if (!isInterface && !isStruct && t.BaseType != null && t.BaseType.FullName != "System.Object")
        {
            bases.Add(FormatType(t.BaseType));
        }
        foreach (var iface in GetDirectInterfaces(t))
        {
            if (IsSaidOf(t, iface))
                bases.Add(FormatType(iface));
        }
        // An interface the class above has too, for which a source has an answer of its own.
        if (t.BaseType != null && _kernel.ExplicitMembers.Where(known => known.StartsWith($"{typeKey}::EXPLICIT:", StringComparison.Ordinal)).Select(known => known[(typeKey.Length + 13)..]).ToArray() is { Length: > 0 } answers)
            foreach (var iface in t.BaseType.GetInterfaces())
                if (FormatType(iface) is var said && !bases.Contains(said) && RuntimeKernelIndex.NormalizeType(said) is var of && answers.Any(answer => answer.StartsWith(of + ".", StringComparison.Ordinal))) bases.Add(said);
        if (Binder!.IsOwned(t) && !AbiBinder.IsStatic(t) && Binder.FormOf(t).Form != Form.Inline) bases.Add("global::FerroUI.DotNet.Interop.IFerroOwned");
        if (Binder.WordsBase(t) is { } words) bases.Add(words);
        bool hasTwin = _table.Twins.ContainsKey(t.FullName ?? "");
        if (hasTwin) bases.Add("global::FerroUI.DotNet.Interop.IFerroTwin");
        var baseList = bases.Count > 0 ? " : " + string.Join(", ", bases) : "";
        var constraintClause = genConstraints;

        if (Layout(t) is { } layout) sb.AppendLine(indent + layout);
        int wordsAt = sb.Length;
        sb.AppendLine($"{indent}{string.Join(" ", mods)} {kindKw} {Esc(StripArity(t.Name))}{genParams}{baseList}{constraintClause}");
        sb.AppendLine($"{indent}{{");
        var mIndent = indent + "    ";
        bool owned = bound && (Binder!.IsOwned(t) || !t.IsValueType);
        if (owned)
            foreach (var member in Binder!.OwnedMembers(t, Esc(StripArity(t.Name)))) sb.AppendLine(mIndent + member);
        else if (bound)
            foreach (var field in Binder!.Fields(t))
                sb.AppendLine($"{mIndent}{(AbiBinder.PublicField(t, field.Snake) != null ? "public" : "internal")} {(isReadOnlyStruct ? "readonly " : "")}{field.Type} {field.Name};");

        foreach (var member in Binder!.SentMembers(t)) sb.AppendLine(mIndent + member);
        if (hasTwin) sb.AppendLine($"{mIndent}object global::FerroUI.DotNet.Interop.IFerroTwin.Twin() => {Twin(t, "this")};");

        EmitTable(sb, t, mIndent);
        foreach (var field in FedFields(t)) sb.AppendLine($"{mIndent}private readonly {FormatType(field.FieldType)} {field.Name};");

        EmitKept(sb, t, mIndent);
        foreach (var member in States(t)) sb.AppendLine(mIndent + member);
        EmitBeside(sb, t, mIndent);

        bool derivesBaseObject = DerivesFrom(t, _profile.Source.BaseObjectFullName);
        bool derivesInteractive = DerivesFrom(t, _profile.Source.Namespace("Interactivity.Interactive"));
        string bareName = StripArity(t.Name);
        if (_table.Parts.TryGetValue(t.FullName ?? "", out var collection) && t.GetField(collection + "Property", BindingFlags.Public | BindingFlags.Static) != null)
        {
            var type = t.GetProperty(collection)!.PropertyType;
            sb.AppendLine($"{mIndent}private protected override void OnTaken() {{ base.OnTaken(); SetValue({collection}Property, global::{_profile.Source.Namespace("Media.MediaParts")}.Take(this, {collection}Property, new {PartsType(type)}())); }}");
        }
        if (_table.Taken.GetValueOrDefault(t.FullName ?? "")?.Split(' ') is [var given, .. var again])
        {
            var read = Binder!.Getter(t, t.GetProperty(given)!) ?? throw new InvalidDataException($"bind.json: nothing reads {t.FullName}.{given}: {Binder.Why}");
            sb.AppendLine($"{mIndent}private protected override void OnTaken() {{ base.OnTaken(); {string.Concat(again.Select(changes => $"{changes} += (_, _) => Take{given}(); "))}Take{given}(); }}");
            sb.AppendLine($"{mIndent}private void Take{given}() {{ if (Given{given} is {{ }} given) Adopt({given}Property, given); }}");
            sb.AppendLine($"{mIndent}private {FormatType(t.GetProperty(given)!.PropertyType)} Given{given} {{ get {read} }}");
        }

        // Index framework property fields and RoutedEvent fields declared on this type for smart property/event wiring
        const BindingFlags declaredFlags = BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance | BindingFlags.Static | BindingFlags.DeclaredOnly;
        bool hasFields = HasFields(t);
        var declaredFields = t.GetFields(declaredFlags).Where(f => (IsMemberVisible(f) || hasFields && !f.IsStatic) && !f.IsSpecialName && !IsCompilerGenerated(f)).ToList();
        var frameworkPropFields = new Dictionary<string, FieldInfo>(StringComparer.Ordinal);
        var routedEventFields = new Dictionary<string, FieldInfo>(StringComparer.Ordinal);
        foreach (var f in declaredFields)
        {
            if (f.IsStatic && f.Name.EndsWith("Property", StringComparison.Ordinal) && IsFrameworkPropertyField(f.FieldType))
                frameworkPropFields[f.Name[..^"Property".Length]] = f;
            if (f.IsStatic && f.Name.EndsWith("Event", StringComparison.Ordinal) && IsRoutedEventField(f.FieldType))
                routedEventFields[f.Name[..^"Event".Length]] = f;
        }

        // 1. Nested types
        foreach (var nested in t.GetNestedTypes(BindingFlags.Public | BindingFlags.NonPublic)
                     .Where(nt => IsWritten(nt) && !IsCompilerGenerated(nt))
                     .OrderBy(nt => nt.Name, StringComparer.Ordinal))
        {
            int before = Unsure.Count;
            if (Certainly(sb, IsInternal(nested) && !IsInternal(t), () => EmitType(sb, nested, mIndent))) continue;
            LeftOut.Add((GetTypeKey(nested), Unsure.Skip(before).First()));
            EmitPart(sb, nested, mIndent);
        }
        foreach (var nested in t.GetNestedTypes(BindingFlags.Public | BindingFlags.NonPublic).Where(nt => _kernel.DeclaredHere.Count > 0 && IsPart(nt) && !IsWritten(nt) && !nt.IsEnum && !nt.IsInterface && !IsCompilerGenerated(nt)).OrderBy(static nt => nt.Name, StringComparer.Ordinal)) EmitPart(sb, nested, mIndent);

        // 2. Fields
        foreach (var f in hasFields ? declaredFields : declaredFields.OrderBy(f => f.Name, StringComparer.Ordinal).ToList())
        {
            if (_kernel.ExplicitMembers.Contains($"{typeKey}::F:{f.Name}") || bound && !f.IsStatic && !(f.IsFamily && Binder!.IsKnown(t))) continue;
            if (Certainly(sb, f.IsAssembly && !IsInternal(t), () => EmitField(sb, t, f, mIndent, isReadOnlyStruct))) continue;
            foreach (var (name, _) in frameworkPropFields.Where(pair => pair.Value == f).ToArray()) frameworkPropFields.Remove(name);
            foreach (var (name, _) in routedEventFields.Where(pair => pair.Value == f).ToArray()) routedEventFields.Remove(name);
        }

        if (IsHeard(t, out var heard, out var more)) sb.AppendLine(mIndent + Hear(t, heard, more));
        foreach (var member in HeardOf(t)) sb.AppendLine(mIndent + member);
        if (_table.Told.TryGetValue(t.FullName ?? "", out var told))
            sb.AppendLine($"{mIndent}static {Esc(bareName)}() {{ {string.Concat(told.Split('|').Select(one => Told(t, one.Split(' '))))}}}");
        EmitCombined(sb, t, mIndent);

        // 3. Constructors
        var ctors = t.GetConstructors(declaredFlags)
            .Where(c => !c.IsStatic && IsMemberVisible(c) && !IsCompilerGenerated(c))
            .OrderBy(c => c.GetParameters().Length)
            .ToList();

        // One whose parameters all have a value is one without parameters for who derives from the class: with another, that would be taken instead.
        static bool TakesNone(ConstructorInfo c) => c.GetParameters().All(static p => p.IsOptional);
        bool hasParameterlessCtor = ctors.Any(c => TakesNone(c) || Lists(t, c) != null) || _kernel.TypesWithCtorParamCounts.Contains($"{typeKey}::0");
        foreach (var c in ctors)
        {
            var ps = c.GetParameters();
            var sigKey = $"{typeKey}::.ctor({string.Join(",", ps.Select(p => RuntimeKernelIndex.NormalizeType(FormatType(p.ParameterType))))})";
            if (_kernel.ExplicitMembers.Contains(sigKey)) continue;
            if (ps.Length == 0 && _kernel.TypesWithCtorParamCounts.Contains($"{typeKey}::0")) continue;
            if (!Certainly(sb, IsMissable(c) && !IsInternal(t) || _table.Internals.Contains(t.FullName ?? ""), () => Own(sb, t, Signature(c), () => EmitConstructor(sb, t, c, mIndent, isStruct, isReadOnlyStruct))) && TakesNone(c)) hasParameterlessCtor = false;
        }
        EmitListed(sb, t, mIndent);

        // A struct whose fields are public and that has no public constructor has one of its fields for the packages.
        if (bound && ctors.Count == 0 && Binder!.Fields(t) is var all && all.Any() && all.All(field => AbiBinder.PublicField(t, field.Snake) != null))
            sb.AppendLine($"{mIndent}internal {Esc(bareName)}({string.Join(", ", all.Select(static field => $"{field.Type} {field.Name}"))}) {{ {string.Join(" ", all.Select(static field => $"this.{field.Name} = {field.Name};"))} }}");

        // Ensure every non-static class without an accessible parameterless ctor has a protected internal parameterless ctor
        // so derived generated classes can always chain cleanly even when upstream used internal constructors. An element FerroUI makes gets its object by it.
        bool isMadeElement = t is { IsSealed: true, IsGenericType: false } && Binder?.FormOf(t).Form == Form.Element;
        if (!isStatic && !isInterface && !isStruct && !hasParameterlessCtor && !ctors.Exists(IsLeft) && !(Parts.Contains(typeKey) && _kernel.TypesWithCtorParamCounts.Any(one => one.StartsWith(typeKey + "::", StringComparison.Ordinal))) && (!inKernel || FirstParts(t).Length > 0 || isMadeElement) && !(owned && (t.IsSealed || Binder!.IsKnown(t)) && !isMadeElement) && t.BaseType?.FullName != "System.Exception" && !IsClosed(t.BaseType))
        {
            var baseCall = FormatBaseCtorCall(t.BaseType);
            sb.AppendLine($"{mIndent}{(t.IsSealed ? "" : "protected ")}internal {Esc(bareName)}(){baseCall} {{{FirstParts(t)} }}");
        }

        EmitEntryPoints(sb, t, mIndent);

        // 4. Properties & Indexers
        var emittedPropNames = new HashSet<string>(StringComparer.Ordinal);
        foreach (var p in isRecord ? t.GetProperties(declaredFlags).Where(static p => p.Name != "EqualityContract") : t.GetProperties(declaredFlags).OrderBy(p => p.Name, StringComparer.Ordinal))
        {
            var g = p.GetGetMethod(true);
            var s = p.GetSetMethod(true);
            bool gVis = g != null && IsMemberVisible(g);
            bool sVis = s != null && IsMemberVisible(s);
            if (!gVis && !sVis || IsOfTable(t, p)) continue;
            var idx = p.GetIndexParameters();
            if (idx.Length == 0)
            {
                if (_kernel.ExplicitMembers.Contains($"{typeKey}::P:{p.Name}")) continue;
                emittedPropNames.Add(p.Name);
            }
            else
            {
                var idxKey = $"{typeKey}::I:{string.Join(",", idx.Select(x => RuntimeKernelIndex.NormalizeType(FormatType(x.ParameterType))))}";
                if (_kernel.ExplicitMembers.Contains(idxKey)) continue;
            }
            // An accessor that is a guess is left out by itself.
            void Emit(StringBuilder into, bool withSetter) => EmitProperty(into, t, p, g, withSetter ? s : null, gVis, withSetter && sVis, mIndent, isInterface, isStruct, isReadOnlyStruct, derivesBaseObject, frameworkPropFields);
            if (sVis && gVis && IsMissable(s!) && !IsInternal(t) && (IsRead(t, p) || GuessesOf(() => Emit(new(), true)) > GuessesOf(() => Emit(new(), false)))) sVis = false;
            bool isMissable = !IsInternal(t) && (!gVis || IsMissable(g!)) && (!sVis || IsMissable(s!));
            if (!Certainly(sb, isMissable, () => Own(sb, t, idx.Length == 0 ? p.Name : "this[]", () => Emit(sb, true))) && isMissable) emittedPropNames.Remove(p.Name);
        }

        // What an interface has an answer for of its own, FerroUI answers for the object of a class that says nothing of it.
        if (_table.Views.ContainsKey(t.FullName ?? ""))
            foreach (var p in t.GetInterfaces().SelectMany(static of => of.GetProperties(BindingFlags.Public | BindingFlags.Instance)).Where(p => p is { GetMethod.IsAbstract: false, SetMethod: null } && !emittedPropNames.Contains(p.Name)))
                if (Binder!.Getter(t, p) is { } viewed && viewed.Contains("FerroAbi.", StringComparison.Ordinal)) sb.AppendLine($"{mIndent}{FormatType(p.PropertyType)} {FormatType(p.DeclaringType!)}.{Esc(p.Name)} {{ get {viewed} }}");

        // 5. Events
        foreach (var e in t.GetEvents(declaredFlags).OrderBy(e => e.Name, StringComparer.Ordinal))
        {
            var a = e.GetAddMethod(true);
            if (a == null || !IsMemberVisible(a)) continue;
            if (_kernel.ExplicitMembers.Contains($"{typeKey}::E:{e.Name}")) continue;
            Certainly(sb, IsMissable(a) && !IsInternal(t), () => Own(sb, t, e.Name, () => EmitEvent(sb, t, e, a, mIndent, isInterface, isStruct, isReadOnlyStruct, derivesInteractive, routedEventFields)));
        }

        EmitFactory(sb, t, mIndent);
        EmitPeerKind(sb, t, mIndent);

        // 6. Methods & Operators (keep record-synthesized public Equals/GetHashCode/ToString/Deconstruct/op_*)
        var methods = t.GetMethods(declaredFlags)
            .Where(m => IsMemberVisible(m))
            .Where(m => !m.Name.StartsWith("<", StringComparison.Ordinal))
            .Where(m => !IsCompilerGenerated(m) || isRecord ? m.Name == "Deconstruct" || !IsCompilerGenerated(m) : m.Name is "Equals" or "GetHashCode" or "ToString" or "Deconstruct" or "op_Equality" or "op_Inequality")
            .Where(m => !(m.IsSpecialName && (m.Name.StartsWith("get_", StringComparison.Ordinal) || m.Name.StartsWith("set_", StringComparison.Ordinal) || m.Name.StartsWith("add_", StringComparison.Ordinal) || m.Name.StartsWith("remove_", StringComparison.Ordinal))))
            .OrderBy(m => m.Name, StringComparer.Ordinal)
            .ThenBy(m => m.GetParameters().Length)
            .ToList();

        foreach (var m in methods)
        {
            if (m.Name == "Finalize" && m.GetParameters().Length == 0 && !isStruct && !isInterface)
            {
                if (!_kernel.ExplicitMembers.Contains($"{typeKey}::M:Finalize`0()"))
                {
                    EmittedMembers++;
                    sb.AppendLine($"{mIndent}~{Esc(StripArity(t.Name))}() {{ }}");
                }
                continue;
            }
            if (m.IsSpecialName && (m.Name is "op_Implicit" or "op_Explicit"))
            {
                var convKey = $"{typeKey}::CONV:{m.Name}:{RuntimeKernelIndex.NormalizeType(FormatType(m.ReturnType))}({RuntimeKernelIndex.NormalizeType(FormatType(m.GetParameters()[0].ParameterType))})";
                if (_kernel.ExplicitMembers.Contains(convKey)) continue;
                Own(sb, t, Signature(m), () => EmitConversionOperator(sb, t, m, mIndent));
                continue;
            }
            if (m.IsSpecialName && Operators.TryGetValue(m.Name, out var opTok))
            {
                var opKey = $"{typeKey}::OP:{opTok}({string.Join(",", m.GetParameters().Select(p => RuntimeKernelIndex.NormalizeType(FormatType(p.ParameterType))))})";
                if (_kernel.ExplicitMembers.Contains(opKey)) continue;
                Own(sb, t, Signature(m), () => EmitOperator(sb, t, m, opTok, mIndent));
                continue;
            }
            if (m.IsSpecialName || IsOfTable(t, m)) continue;

            var ma = m.IsGenericMethod ? m.GetGenericArguments().Length : 0;
            var ps = m.GetParameters();
            var mKey = $"{typeKey}::M:{m.Name}`{ma}({string.Join(",", ps.Select(p => RuntimeKernelIndex.NormalizeType(FormatType(p.ParameterType))))})";
            if (_kernel.ExplicitMembers.Contains(mKey)) continue;

            Certainly(sb, IsMissable(m) && !IsInternal(t), () => Own(sb, t, Signature(m), () => EmitMethod(sb, t, m, mIndent, isInterface, isStruct, isReadOnlyStruct, frameworkPropFields)));
        }

        foreach (var (property, of, body) in Answered(t)) sb.AppendLine($"{mIndent}{FormatType(property.PropertyType)} {FormatType(of.DeclaringType!)}.{Esc(of.Name)} {Official(body)}");

        // 7. Explicit interface implementations for directly implemented interfaces (including on abstract classes)
        if (!isInterface && !isStatic)
        {
            int membersAt = sb.Length;
            EmitMissingInterfaceImplementations(sb, t, mIndent);
            // A member of an interface that asks FerroUI, in a class that does not otherwise.
            if (!mods.Contains("unsafe") && sb.ToString(membersAt, sb.Length - membersAt).Contains("&__", StringComparison.Ordinal)) sb.Insert(sb.ToString(wordsAt, membersAt - wordsAt).IndexOf("partial ", StringComparison.Ordinal) + wordsAt, "unsafe ");
        }

        sb.AppendLine($"{indent}}}");
        if (Valued(t) is { } valued) sb.AppendLine(indent + valued);
    }

    private void EmitField(StringBuilder sb, Type owner, FieldInfo f, string indent, bool isReadOnlyStruct)
    {
        EmittedMembers++;
        var vis = IsNamed(f) ? "internal" : GetFieldVisibility(f);
        if (Row(f, vis) is { } row)
        {
            sb.AppendLine(indent + row);
            return;
        }
        var fType = TypeOf(f);
        EmitAttributes(sb, f, indent);

        if (f.IsLiteral && !f.IsInitOnly)
        {
            sb.AppendLine($"{indent}{vis} const {fType} {Esc(f.Name)} = {(f.FieldType.IsEnum && !owner.IsEnum ? $"({fType})({FormatLiteral(f.GetRawConstantValue(), f.FieldType)})" : FormatLiteral(f.GetRawConstantValue(), f.FieldType))};");
            return;
        }

        var mods = new List<string> { vis };
        if (f.IsStatic) mods.Add("static");
        if (f.IsInitOnly || (isReadOnlyStruct && !f.IsStatic)) mods.Add("readonly");

        string init = "";
        if (f.IsStatic)
        {
            if (_facts.Unsaid.Contains($"{owner.FullName}.{f.Name}") || _facts.Unsaid.Contains(owner.FullName!) || f.IsInitOnly && owner.ContainsGenericParameters && !IsFrameworkPropertyField(f.FieldType)) Guess(owner, f.Name);
            if (IsFrameworkPropertyField(f.FieldType))
                init = IsLate(owner, f.Name) ? "" : " = " + BuildFrameworkPropertyInitializer(owner, f);
            else if (IsRoutedEventField(f.FieldType))
                init = " = " + BuildRoutedEventInitializer(owner, f);
            else if (f.IsInitOnly)
            {
                var known = _facts.Values.GetValueOrDefault($"{owner.FullName}.{f.Name}");
                if (known is null) Guess(owner, f.Name);
                init = $" = {known ?? "default!"}";
            }
        }
        if (owner.IsExplicitLayout && !f.IsStatic && f.GetCustomAttributesData().FirstOrDefault(static a => a.AttributeType.Name == "FieldOffsetAttribute") is { } offset)
            sb.AppendLine($"{indent}[global::System.Runtime.InteropServices.FieldOffset({offset.ConstructorArguments[0].Value})]");
        sb.AppendLine($"{indent}{string.Join(" ", mods)} {fType} {Esc(f.Name)}{init};");
    }

    /// <summary>The default value of a property is a static member of its own class, or made by one. The static fields of the parts of a class are set in the
    /// order of their files, which says nothing of what is needed first, so the static constructor makes such a property: it comes after all of them.</summary>
    private bool IsLate(Type owner, string field)
    {
        const BindingFlags all = BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Static | BindingFlags.DeclaredOnly;
        var name = $"{owner.FullName}.{field}";
        if ((_facts.Properties.GetValueOrDefault(name)?.Default ?? _table.Defaults.GetValueOrDefault(name)) is not { } value) return false;
        var of = $"global::{owner.FullName}.";
        // A function without the name of a class is one this package has in the class (`defaults` of bind.json).
        return value.StartsWith(of, StringComparison.Ordinal)
            ? owner.GetMember(string.Concat(value.Skip(of.Length).TakeWhile(static c => char.IsLetterOrDigit(c) || c == '_')), all) is [not FieldInfo { IsLiteral: true } and not Type, ..]
            : char.IsUpper(value[0]) && value.IndexOf('(') is > 0 and var end && value.AsSpan(0, end).IndexOfAny('.', ':') < 0;
    }

    /// <summary>The classes that have the first assembly get what it needs of the one with the controls (`InputArgumentsOfControls`): those with objects of FerroUI that derive from a class of the first
    /// one, as the first object there is may be of any, and those that declare an event with arguments of this one. That of all controls is written by hand.</summary>
    private static HashSet<string> Givers(Assembly assembly) => assembly.GetName().Name != ProjectionProfile.Current.SourceAssembly("Controls") ? [] : [.. assembly.GetTypes()
        .Where(t => t is { IsPublic: true, IsClass: true, IsGenericType: false } && t.FullName != ProjectionProfile.Current.Source.Namespace("Controls.Control") && (t.BaseType is { } above && above.Assembly != assembly && ElementBinder.IsObject(t)
            || t.GetFields(BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Static | BindingFlags.DeclaredOnly).Any(f => f.FieldType is { Name: "RoutedEvent`1" } of && of.GetGenericArguments()[0].Assembly == assembly)))
        .Select(static t => t.FullName!)];

    /// <summary>What the classes of this assembly do before their first object, as in the original: they give properties of others another default.</summary>
    public string? EmitStarts(Assembly assembly)
    {
        // "Class: Property" says the default a class has for a property of another one.
        var said = _table.Defaults.Where(static one => one.Key.Contains(": ", StringComparison.Ordinal)).Select(static one => new PropertyFacts.Override(one.Key.Split(": ")[0], one.Key.Split(": ")[1], one.Value));
        var defaults = _facts.Overrides.Values.SelectMany(static all => all).Concat(said).ToLookup(static one => one.Type);
        var late = _facts.Properties.Keys.Concat(_table.Defaults.Keys.Where(static key => !key.Contains(": ", StringComparison.Ordinal))).Distinct().Select(static key => (Type: key[..key.LastIndexOf('.')], Field: key[(key.LastIndexOf('.') + 1)..]))
            .Where(one => assembly.GetType(one.Type) is { } owner && IsLate(owner, one.Field)).ToLookup(static one => one.Type, static one => one.Field);
        var givers = Givers(assembly);
        var starts = defaults.Select(static of => of.Key).Concat(late.Select(static of => of.Key)).Concat(givers).Distinct().Where(type => !_kernel.LinkedTypes.Contains(type) && assembly.GetType(type) != null)
            .Order(StringComparer.Ordinal).Select(Start).ToArray();
        return starts.Length == 0 ? null : $$"""
            // <auto-generated>FerroUI.DotNet.Generator, from bindings/dotnet/model/properties.json and bindings/dotnet/bind.json</auto-generated>
            #nullable enable

            {{string.Join("\n\n", starts)}}

            """;

        string Start(string type)
        {
            var name = type[(type.LastIndexOf('.') + 1)..];
            var made = late[type].Order(StringComparer.Ordinal).Select(field => $"{field} = {BuildFrameworkPropertyInitializer(assembly.GetType(type)!, assembly.GetType(type)!.GetField(field, BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Static)!)};");
            // A property the class declares for itself too has the default there; that comes before the first object with the static constructor.
            var says = defaults[type].Where(one => _facts.Properties.GetValueOrDefault($"{type}{one.Property[one.Property.LastIndexOf('.')..]}Property")?.From != one.Property + "Property")
                .Select(one => $"global::{one.Property}Property.OverrideDefaultValue(typeof({name}), {one.Default});");
            return $$"""
                namespace {{type[..^(name.Length + 1)]}}
                {
                    public partial {{(IsRecordHere(assembly.GetType(type)!) ? "record class" : "class")}} {{name}}
                    {
                        static {{name}}()
                        {
                {{string.Concat(made.Concat(says).Concat(givers.Contains(type) ? [$"global::{_profile.Source.Namespace("Controls.InputArgumentsOfControls")}.Give();"] : []).Select(static one => $"            {one}\n"))}}        }
                    }
                }
                """;
        }
    }

    /// <summary>What is true of a value a property takes, by what is recorded of those it refuses.</summary>
    private static string Taken(Type type, string[] refused, double? most, string value)
    {
        if (type.IsEnum) return $"global::System.Enum.IsDefined({value})";
        if (type.FullName == ProjectionProfile.Current.Source.Namespace("Thickness")) return string.Join(" && ", new[] { "Left", "Top", "Right", "Bottom" }.Select(side => Taken(typeof(double), refused, most, $"{value}.{side}")));
        if (type.FullName is not ("System.Double" or "System.Int32" or "System.TimeSpan")) throw new NotSupportedException($"Nothing is known of the values of {type} a property refuses.");
        bool Refuses(string what) => refused.Contains(what);
        // A comparison with NaN is false.
        bool takesNaN = type.FullName == "System.Double" && !Refuses("NaN");
        var zero = type.FullName == "System.TimeSpan" ? "global::System.TimeSpan.Zero" : "0";
        var said = new List<string>();
        if (type.FullName == "System.Double" && Refuses("Infinite")) said.Add(takesNaN ? $"!double.IsInfinity({value})" : $"double.IsFinite({value})");
        else if (Refuses("NaN") && !Refuses("Negative")) said.Add($"!double.IsNaN({value})");
        if (Refuses("Negative")) said.Add((takesNaN, Refuses("Zero")) switch { (true, true) => $"!({value} <= {zero})", (true, _) => $"!({value} < {zero})", (_, true) => $"{value} > {zero}", _ => $"{value} >= {zero}" });
        if (most is { } limit) said.Add($"{value} <= {limit.ToString("R", System.Globalization.CultureInfo.InvariantCulture)}");
        return string.Join(" && ", said);
    }

    private static bool Derives(Type owner, string from) => owner.BaseType is { } next && (next.FullName == from || Derives(next, from));

    private string BuildFrameworkPropertyInitializer(Type owner, FieldInfo f)
    {
        var fact = _facts.Properties.GetValueOrDefault($"{owner.FullName}.{f.Name}");
        var known = "";
        // A property of the base class, which this one shows to more callers.
        if (fact is { From: { } above, Default: null, Mode: null, Validates: false } && Derives(owner, above[..above.LastIndexOf('.')])) return "global::" + above;
        if ((fact?.Default ?? _table.Defaults.GetValueOrDefault($"{owner.FullName}.{f.Name}")) is { } value) known += $", defaultValue: {value}";
        if (fact?.From is { } from && !(owner.IsAbstract && owner.IsSealed) && f.FieldType.Name is "StyledProperty`1" or "AttachedProperty`1")
        {
            var value1 = FormatType(f.FieldType.GetGenericArguments()[0]);
            var metadata = fact!.Default is null && fact.Mode is null && !fact.Validates ? ""
                : $"new global::{_profile.Source.Namespace("StyledPropertyMetadata")}<{value1}>({string.Join(", ", new[] { fact.Default is { } d ? $"new global::{_profile.Source.Namespace("Data.Optional")}<{value1}>({d})" : null, fact.Mode is { } m ? $"defaultBindingMode: global::{_profile.Source.Namespace("Data.BindingMode")}.{m}" : null, fact.Validates ? "enableDataValidation: true" : null }.OfType<string>())})";
            return $"global::{fact.From}.AddOwner<{FormatType(owner)}>({metadata})";
        }
        if (fact?.Inherits == true) known += ", inherits: true";
        if (fact?.Mode is { } mode) known += $", defaultBindingMode: global::{_profile.Source.Namespace("Data.BindingMode")}.{mode}";
        if (fact is { Refuses: { } refuses } && f.FieldType.Name is "StyledProperty`1" or "AttachedProperty`1")
        {
            known += $", validate: static value => {Taken(f.FieldType.GetGenericArguments()[0], refuses.Split(", "), fact.Most, "value")}";
        }
        if (fact?.Validates == true && (f.FieldType.Name is "StyledProperty`1" or "DirectProperty`2")) known += ", enableDataValidation: true";
        var propName = f.Name.EndsWith("Property", StringComparison.Ordinal) ? f.Name[..^"Property".Length] : f.Name;
        var ownerType = fact?.Owner ?? FormatType(owner);
        bool isStaticOwner = owner.IsClass && owner.IsAbstract && owner.IsSealed;
        var ft = f.FieldType;
        var genName = ft.IsGenericType ? StripArity(ft.GetGenericTypeDefinition().Name) : ft.Name;

        if (genName == "StyledProperty" && ft.IsGenericType && !isStaticOwner)
        {
            var valType = FormatType(ft.GetGenericArguments()[0]);
            return Bringing(ft.GetGenericArguments()[0], $"global::{_profile.Source.PropertyFullName}.Register<{ownerType}, {valType}>(\"{propName}\"{known})");
        }
        if (genName == "DirectProperty" && ft.IsGenericType && ft.GetGenericArguments().Length == 2)
        {
            var oType = FormatType(ft.GetGenericArguments()[0]);
            var valType = FormatType(ft.GetGenericArguments()[1]);
            // The same property with another owner, by either of which its value is found.
            if (fact?.From is { } first) return $"global::{first}.AddOwner<{oType}>({DirectAccess(owner, propName)}{known.Replace("defaultValue:", "unsetValue:")})";
            return Bringing(ft.GetGenericArguments()[1], $"global::{_profile.Source.PropertyFullName}.RegisterDirect<{oType}, {valType}>(\"{propName}\", {DirectAccess(owner, propName)}{known.Replace("defaultValue:", "unsetValue:")})");
        }
        if (genName == "AttachedProperty" || genName == _profile.Source.TypePrefix + "Property" && ft.IsGenericType)
        {
            var valType = FormatType(ft.GetGenericArguments()[0]);
            return Bringing(ft.GetGenericArguments()[0], isStaticOwner
                ? $"global::{_profile.Source.PropertyFullName}.RegisterAttached<global::{_profile.Source.BaseObjectFullName}, {valType}>(\"{propName}\", typeof({ownerType}){known})"
                : $"global::{_profile.Source.PropertyFullName}.RegisterAttached<{ownerType}, global::{_profile.Source.BaseObjectFullName}, {valType}>(\"{propName}\"{known})");
        }
        return "default!";
    }

    /// <summary>The registration of a property with values of a type that have code of their own (<c>brought</c> in bind.json): a program has it where it has such a property.</summary>
    private string Bringing(Type value, string registered) => _table.Brought.TryGetValue(value.ToString(), out var brought) && brought.Split(" = ") is [var place, var code] ? $"global::{_profile.Source.PropertyFullName}.Brought(ref {place}, {code}, {registered})" : registered;

    /// <summary>Whether a value is an object of its own for each that has it.</summary>
    private static bool IsMade(string value) => value.StartsWith("new", StringComparison.Ordinal) && !value.StartsWith($"new global::{ProjectionProfile.Current.Source.Namespace("Media.Immutable")}", StringComparison.Ordinal)
        && !value.StartsWith($"new global::{ProjectionProfile.Current.Source.Namespace("Animation.IterationCount")}(", StringComparison.Ordinal);

    /// <summary>The getter and the setter of a direct property: those of a property written by hand; one that is
    /// generated reads the property, which keeps the value.</summary>
    private string DirectAccess(Type owner, string name)
    {
        if (!_kernel.ExplicitMembers.Contains($"{GetTypeKey(owner)}::P:{name}") && !_table.Trees.ContainsKey($"{owner.FullName}.{name}") && _table.Parts.GetValueOrDefault(owner.FullName ?? "") != name)
            // No object of an abstract class says what a new one has: that is the value the property has where nobody set one.
            return $"static _ => {(_facts.Values.GetValueOrDefault($"{owner.FullName}.{name}") ?? (owner.IsAbstract ? _facts.Properties.GetValueOrDefault($"{owner.FullName}.{name}Property")?.Default : null)) switch { { } value when !IsMade(value) => value, _ => "default!" }}, null";
        var property = owner.GetProperty(name, BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance | BindingFlags.DeclaredOnly);
        if (property?.GetMethod is null) return "static _ => default!, null";
        return property.SetMethod is { IsPrivate: false, IsAssembly: false } ? $"static o => o.{Esc(name)}, static (o, v) => o.{Esc(name)} = v" : $"static o => o.{Esc(name)}, null";
    }

    private string BuildRoutedEventInitializer(Type owner, FieldInfo f)
    {
        var evName = f.Name.EndsWith("Event", StringComparison.Ordinal) ? f.Name[..^"Event".Length] : f.Name;
        var ownerType = FormatType(owner);
        bool isStaticOwner = owner.IsClass && owner.IsAbstract && owner.IsSealed;
        var ft = f.FieldType;
        var fact = _facts.Events.GetValueOrDefault($"{owner.FullName}.{f.Name}");
        if (fact?.From is { } from && from != $"{owner.FullName}.{f.Name}") return "global::" + from.Replace('+', '.');
        evName = fact?.Name ?? evName;
        string routes = string.Join(" | ", (fact?.Routes ?? "Bubble").Split(", ").Select(route => $"global::{_profile.Source.Namespace("Interactivity.RoutingStrategies")}." + route));
        var argsType = ft.IsGenericType
            ? FormatType(ft.GetGenericArguments()[0])
            : $"global::{_profile.Source.Namespace("Interactivity.RoutedEventArgs")}";
        return isStaticOwner
            ? $"global::{_profile.Source.Namespace("Interactivity.RoutedEvent")}.Register<{argsType}>(\"{evName}\", {routes}, typeof({ownerType}))"
            : $"global::{_profile.Source.Namespace("Interactivity.RoutedEvent")}.Register<{ownerType}, {argsType}>(\"{evName}\", {routes})";
    }

    /// <summary>Whether a constructor has nothing to do: it takes nothing, and the class has nothing but its events.</summary>
    private static bool IsEmpty(Type owner, ConstructorInfo c)
        => c.GetParameters().Length == 0 && owner.BaseType?.FullName == "System.Object"
            && owner.GetFields(BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance | BindingFlags.DeclaredOnly).All(field => owner.GetEvent(field.Name, BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance) != null);

    private void EmitConstructor(StringBuilder sb, Type owner, ConstructorInfo c, string indent, bool isStruct, bool isReadOnlyStruct)
    {
        EmittedMembers++;
        EmitAttributes(sb, c, indent);
        var vis = GetMethodVisibility(c);
        var pars = FormatParameters(c.GetParameters());
        var name = Esc(StripArity(owner.Name));
        // One of a source is written as it is there.
        if (IsLeft(c) && _plain.Constructor(c, IsSaid(c)) is var (chained, body))
        {
            sb.AppendLine($"{indent}{vis} {name}({pars}){chained} {Official(body)}");
            return;
        }
        if (Shaped(owner, c) is { } shaped)
        {
            sb.AppendLine($"{indent}{vis} {name}({pars}) {shaped}");
            return;
        }
        if (Listed(owner, c) is { } listed)
        {
            sb.AppendLine($"{indent}{vis} {name}({pars}){listed}");
            return;
        }
        if (Heard(owner, c) is { } heard)
        {
            sb.AppendLine($"{indent}{vis} {name}({pars}){heard}");
            return;
        }
        if (IsBound(owner) && Binder!.Constructor(owner, c) is { } called)
        {
            if (Binder.IsDescribed(owner))
            {
                sb.AppendLine($"{indent}{vis} {name}({pars}) {Binder.Describe(owner, c)}");
                sb.AppendLine($"{indent}private void Make({pars}) {called}");
                return;
            }
            // The class above it owns the same object. It gets no owner beside that this one makes: one with nothing to release is work for the finalizer.
            string above = called[0] != '{' || owner.BaseType is not { } of || !Binder.IsOwned(of) ? "" : Binder.IsMadeBelow(of) && called.Contains("_ferro = ", StringComparison.Ordinal) ? $" : base({AbiBinder.NoOwner})" : " : base(0ul)";
            sb.AppendLine($"{indent}{vis} {name}({pars}){above} {called}");
            return;
        }
        if (!isStruct && Binder?.Net(owner, c, "new") is { } own)
        {
            sb.AppendLine($"{indent}{vis} {name}({pars}){FormatCarryingBaseCall(owner.BaseType!, c)} {own}");
            return;
        }
        if (!isStruct && Binder?.Continued(owner, c) is { } continued)
        {
            sb.AppendLine($"{indent}{vis} {name}({pars}) : this() {continued}");
            return;
        }
        if (IsBound(owner) && !isStruct) Missing(owner, Signature(c), "");
        if ((LoadingBody(owner, c) ?? Feeding(owner, c)) is { } loading)
        {
            sb.AppendLine($"{indent}{vis} {name}({pars}) {loading}");
            return;
        }
        if (KeptConstructor(owner, c) is { } keeps)
        {
            sb.AppendLine($"{indent}{vis} {name}({pars}){FormatCarryingBaseCall(owner.BaseType!, c)} {keeps}");
            return;
        }
        if (FromText(owner, c) is { } made)
        {
            sb.AppendLine($"{indent}{vis} {name}({pars}) {made}");
            return;
        }
        if (Fitted(owner, c) is { } fits)
        {
            sb.AppendLine($"{indent}{vis} {name}({pars}){fits}");
            return;
        }
        var plain = _plain.Constructor(c, IsSaid(c));
        if (plain is null && !IsEmpty(owner, c) || IsBaseObject(owner) && !IsAsked(owner) && !IsSaid(owner, c)) Guess(owner, Signature(c));
        else if (plain != null && (isStruct || SetsMore(owner, plain.Value.Body) || plain.Value.Chained.Length > 0 && !plain.Value.Chained.EndsWith("()", StringComparison.Ordinal) || c.GetParameters().Length > 0 || IsSaid(owner, c) && plain.Value.Body != "{ }" || (plain.Value.Body != "{ }" || plain.Value.Chained.EndsWith(')') && !plain.Value.Chained.EndsWith("()", StringComparison.Ordinal)) && !IsBaseObject(owner)) && owner.GetProperties(BindingFlags.Public | BindingFlags.Instance | BindingFlags.DeclaredOnly).All(p => !IsByHand(owner, p) || p.GetSetMethod() != null || !plain.Value.Body.Contains($"this.{Esc(p.Name)} = ", StringComparison.Ordinal)))
        {
            sb.AppendLine($"{indent}{vis} {name}({pars}){plain.Value.Chained} {(plain.Value.Chained.StartsWith(" : this", StringComparison.Ordinal) ? Official(plain.Value.Body) : Official(WithParts(owner, plain.Value.Body)))}");
            return;
        }
        // What gives a value to a property that is taken from the original is taken with it.
        if (plain != null && Parts.Contains(GetTypeKey(owner)) && owner.GetProperties(BindingFlags.Public | BindingFlags.Instance | BindingFlags.DeclaredOnly).Any(p => IsByHand(owner, p) && plain.Value.Body.Contains($"this.{Esc(p.Name)} = ", StringComparison.Ordinal))) Guess(owner, Signature(c));
        if (plain is null && !owner.IsAbstract && Absent(owner, c) is { } refused)
        {
            sb.AppendLine($"{indent}{vis} {name}({pars}){FormatCarryingBaseCall(owner.BaseType!, c)} {{ {refused}; }}");
            return;
        }
        // What the class sets of the classes above it.
        var set = string.Concat(_facts.Values.Where(pair => pair.Key.StartsWith(owner.FullName + ".", StringComparison.Ordinal) && pair.Key.LastIndexOf('.') == owner.FullName!.Length)
            .Select(pair => (Name: pair.Key[(owner.FullName!.Length + 1)..], pair.Value)).Where(pair => _table.Parts.GetValueOrDefault(owner.FullName!) != pair.Name && owner.GetProperty(pair.Name, BindingFlags.Public | BindingFlags.Instance) is { } p
                && (p.DeclaringType != owner || IsMade(pair.Value) && p.GetSetMethod() != null && !IsByHand(owner, p) && !Shows(owner, p.GetSetMethod()!) && owner.GetField(pair.Name + "Property", BindingFlags.Public | BindingFlags.Static | BindingFlags.DeclaredOnly) != null))
            .Select(pair => $" {Esc(pair.Name)} = {pair.Value};"));
        var carried = set + string.Concat(Carried(owner, c).Select(pair => pair.Property.GetSetMethod() is null && !IsPlain(owner, pair.Property) && IsAsked(owner) && Binder?.Given(owner, pair.Property, pair.Value) is { } given ? " " + given
            : Given(owner, pair.Property, pair.Value)));
        if (isStruct)
        {
            // The public fields of a value have what the parameters of their names are given.
            carried += string.Concat(c.GetParameters().Select(p => (Of: p, Field: owner.GetFields(BindingFlags.Public | BindingFlags.Instance).FirstOrDefault(f => f.FieldType == p.ParameterType && string.Equals(f.Name, p.Name, StringComparison.OrdinalIgnoreCase)))).Where(static pair => pair.Field != null).Select(pair => $" this.{Esc(pair.Field!.Name)} = {Esc(pair.Of.Name!)};"));
            sb.AppendLine($"{indent}{vis} {name}({pars}) {Missing(owner, $"new({string.Join(",", c.GetParameters().Select(static p => p.ParameterType.Name))})", $"{{ this = default;{(IsBound(owner) ? "" : carried)} }}")}");
        }
        else
        {
            var baseCall = FormatCarryingBaseCall(owner.BaseType!, c);
            sb.AppendLine($"{indent}{vis} {name}({pars}){baseCall} {{{Refused(owner, c)}{(carried.Contains($" {_table.Parts.GetValueOrDefault(owner.FullName ?? "")} = ", StringComparison.Ordinal) ? "" : FirstParts(owner))}{Begun(owner)}{(IsBound(owner) ? "" : carried)} }}");
        }
    }

    /// <summary>The objects a class of the property system gives its own styled properties at the beginning. An element FerroUI has made has its values already.</summary>
    private string Begun(Type owner)
    {
        var given = _facts.Given.Where(pair => pair.Key.StartsWith(owner.FullName + ".", StringComparison.Ordinal) && pair.Key.LastIndexOf('.') == owner.FullName!.Length)
            .Select(pair => (Name: pair.Key[(owner.FullName!.Length + 1)..], Said: pair.Value.Split(' ', 2))).Where(one => _table.Parts.GetValueOrDefault(owner.FullName!) != one.Name)
            .Select(one => one.Said[0] == "Current" ? $"SetCurrentValue({one.Name}Property, {one.Said[1]});" : $"SetValue({one.Name}Property, {one.Said[1]}{(one.Said[0] == "LocalValue" ? "" : $", global::{_profile.Source.Namespace("Data.BindingPriority")}.{one.Said[0]}")});").ToArray();
        return given.Length == 0 ? "" : $" if (!global::{_profile.Source.Namespace("FerroObjects")}.IsTaking) {(given.Length == 1 ? given[0] : $"{{ {string.Join(' ', given)} }}")}";
    }

    /// <summary>Whether a constructor gives a property of its class a value that is not said where the property is.</summary>
    private bool SetsMore(Type owner, string body)
        => owner.GetProperties(BindingFlags.Public | BindingFlags.Instance | BindingFlags.DeclaredOnly).Any(p => !_facts.Values.ContainsKey($"{owner.FullName}.{p.Name}") && body.Contains($"this.{Esc(p.Name)} = ", StringComparison.Ordinal));

    /// <summary>The parts an object has from the start. One FerroUI made has its own already; what the constructor of such an object makes is one of the program.</summary>
    private string FirstParts(Type owner) => _table.Parts.TryGetValue(owner.FullName ?? "", out var parts) && owner.GetProperty(parts) is { SetMethod: not null } made && !IsByHand(owner, made) ? $" if (!_isOfFerro) {parts} = new{(made.PropertyType.IsInterface ? " " + PartsType(made.PropertyType) : "")}();" : "";

    /// <summary>The class of the parts of an object: a property that says only that it is a list has points.</summary>
    private string PartsType(Type property) => property.IsInterface ? $"global::{_profile.Source.Namespace("Points")}" : FormatType(property);

    private string ConstructorKey(Type owner, ConstructorInfo c)
        => $"{GetTypeKey(owner)}::.ctor({string.Join(",", c.GetParameters().Select(p => RuntimeKernelIndex.NormalizeType(FormatType(p.ParameterType))))})";

    private bool IsByHand(Type owner, PropertyInfo property) => _kernel.ExplicitMembers.Contains($"{GetTypeKey(owner)}::P:{property.Name}");

    /// <summary>The properties that have their values from the parameters of a constructor: those of the same name, the only one of
    /// the type of an only parameter, or those that a `source` has too.</summary>
    private IEnumerable<(PropertyInfo Property, string Value)> Carried(Type owner, ConstructorInfo c)
    {
        var known = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        foreach (var (property, value, parameter) in CarriedByName(owner, c))
        {
            known.Add(property.Name);
            known.Add(parameter.Name!);
            yield return (property, Defaulted(owner, parameter.ParameterType, value));
        }
        var own = owner.GetProperties(BindingFlags.Public | BindingFlags.Instance | BindingFlags.DeclaredOnly).Where(p => p.GetIndexParameters().Length == 0 && p.CanRead && !p.GetGetMethod()!.IsAbstract && !IsByHand(owner, p) && (p.GetSetMethod() != null || IsPlain(owner, p) || _plain.Body(p.GetGetMethod()!) == null)).ToArray();
        foreach (var pair in CarriedOtherwise(owner, c, own, known)) yield return pair;
    }

    private IEnumerable<(PropertyInfo Property, string Value, ParameterInfo Parameter)> CarriedByName(Type owner, ConstructorInfo c)
    {
        var own = owner.GetProperties(BindingFlags.Public | BindingFlags.Instance | BindingFlags.DeclaredOnly).Where(p => p.GetIndexParameters().Length == 0 && p.CanRead).ToArray();
        var parameters = c.GetParameters();
        // The parts of the only value it has: `width` and `height` for a size.
        if (parameters.Length > 1 && own is [var whole] && whole.PropertyType.GetConstructors().Any(made => made.GetParameters().Length == parameters.Length
            && made.GetParameters().Zip(parameters).All(static pair => pair.First.ParameterType == pair.Second.ParameterType && string.Equals(pair.First.Name, pair.Second.Name, StringComparison.OrdinalIgnoreCase))))
        {
            yield return (whole, $"new {FormatType(whole.PropertyType)}({string.Join(", ", parameters.Select(static p => Esc(p.Name!)))})", parameters[0]);
            yield break;
        }
        foreach (var parameter in parameters)
        {
            if (parameter.ParameterType.IsByRef) continue;
            if (own.FirstOrDefault(p => string.Equals(p.Name, parameter.Name, StringComparison.OrdinalIgnoreCase)) is { } said && said.GetSetMethod() == null && !IsPlain(owner, said) && _plain.Body(said.GetMethod!) != null) continue;
            var property = own.FirstOrDefault(p => string.Equals(p.Name, parameter.Name, StringComparison.OrdinalIgnoreCase) && p.PropertyType.IsAssignableFrom(parameter.ParameterType));
            if (property is null && own.FirstOrDefault(p => string.Equals(p.Name, parameter.Name, StringComparison.OrdinalIgnoreCase) && IsListOf(p.PropertyType, parameter.ParameterType)) is { } list && !IsByHand(owner, list))
            {
                yield return (list, $"global::System.Linq.Enumerable.ToArray({Esc(parameter.Name!)} ?? [])", parameter);
                continue;
            }
            // Points a list has are in the class of points.
            if (property is null && own.FirstOrDefault(p => string.Equals(p.Name, parameter.Name, StringComparison.OrdinalIgnoreCase) && p.Name == _table.Parts.GetValueOrDefault(owner.FullName ?? "") && p.PropertyType.IsInterface) is { } points)
            {
                yield return (points, $"new {PartsType(points.PropertyType)}({Esc(parameter.Name!)})", parameter);
                continue;
            }
            if (property is null && own.FirstOrDefault(p => string.Equals(p.Name, parameter.Name, StringComparison.OrdinalIgnoreCase) && p.GetSetMethod() != null && !p.PropertyType.IsAbstract
                && p.PropertyType.GetConstructor([parameter.ParameterType]) != null) is { } made)
            {
                yield return (made, $"new {FormatType(made.PropertyType)}({Esc(parameter.Name!)})", parameter);
                continue;
            }
            // A parameter with the end of the name of a property: `combineMode` for `GeometryCombineMode`. The classes above count too.
            if (property is null && IsAsked(owner) && owner.GetProperties(BindingFlags.Public | BindingFlags.Instance).Where(p => p.GetSetMethod() != null && p.PropertyType == parameter.ParameterType
                && p.Name.EndsWith(parameter.Name!, StringComparison.OrdinalIgnoreCase)).ToArray() is [var named]) property = named;
            if (property is null && own.Where(p => !IsByHand(owner, p) && PartOf(p, parameter) != null).ToArray() is [var part])
            {
                yield return (part, PartOf(part, parameter)!, parameter);
                continue;
            }
            if (property is null && (parameters.Length == 1 || parameter.ParameterType.IsEnum && parameters.Count(p => p.ParameterType == parameter.ParameterType) == 1) && own.Where(p => p.PropertyType == parameter.ParameterType).ToArray() is [var only]) property = only;
            // Nothing given is the value the property has by itself.
            if (property is null && parameter.ParameterType.IsGenericType && parameter.ParameterType.Name == "Nullable`1" && own.FirstOrDefault(p => string.Equals(p.Name, parameter.Name, StringComparison.OrdinalIgnoreCase) && p.GetSetMethod() != null
                && p.PropertyType == parameter.ParameterType.GetGenericArguments()[0]) is { } usual)
            {
                yield return (usual, $"{Esc(parameter.Name!)} ?? {_facts.Values.GetValueOrDefault($"{owner.FullName}.{usual.Name}") ?? "default"}", parameter);
                continue;
            }
            if (property is null || IsByHand(owner, property) && property.GetSetMethod() is null) continue;
            if (property.GetGetMethod()!.IsAbstract || HasAttr(property.PropertyType, "System.Runtime.CompilerServices.IsByRefLikeAttribute") && !HasAttr(owner, "System.Runtime.CompilerServices.IsByRefLikeAttribute")) continue;
            yield return (property, Esc(parameter.Name!), parameter);
        }
        // What only one of the parameters has, too: `RootVisual` of a `presentationSource`. The constructor throws where there is none.
        foreach (var property in own.Where(p => p.GetSetMethod() != null && !p.PropertyType.IsValueType && !IsByHand(owner, p) && !parameters.Any(a => string.Equals(p.Name, a.Name, StringComparison.OrdinalIgnoreCase))))
            if (parameters.Length > 1 && _plain.Exception(c) is { } refused && parameters.Where(a => a.ParameterType.GetProperty(property.Name) is { CanRead: true } of && property.PropertyType == of.PropertyType).ToArray() is [var has])
                yield return (property, $"{Esc(has.Name!)}.{Esc(property.Name)} ?? throw new global::System.{refused}(\"{has.Name} has no {property.Name}.\")", has);
        if (parameters is not [{ ParameterType.IsByRef: false } source] || source.Name != "source" && !(IsImmutable(owner) && source.ParameterType.IsInterface && source.ParameterType.IsAssignableFrom(owner))) yield break;
        var types = source.ParameterType.IsInterface ? source.ParameterType.GetInterfaces().Prepend(source.ParameterType) : [source.ParameterType];
        foreach (var property in own.Where(p => !IsByHand(owner, p) && !p.GetGetMethod()!.IsAbstract))
            if (types.SelectMany(type => type.GetProperties(BindingFlags.Public | BindingFlags.Instance)).FirstOrDefault(p => p.Name == property.Name && p.CanRead && property.PropertyType.IsAssignableFrom(p.PropertyType)) is { } theirs)
            {
                var value = $"{Esc(source.Name!)}.{Esc(property.Name)}";
                yield return (property, (IsImmutable(owner) ? Immutably(theirs.PropertyType, value, property.Name) : null) ?? value, source);
            }
    }

    /// <summary>Whether a property has a list or an array of what a parameter lists.</summary>
    private static bool IsListOf(Type property, Type parameter)
        => property.IsSZArray && parameter.IsGenericType && parameter.GetGenericTypeDefinition().FullName == "System.Collections.Generic.IEnumerable`1" && property.GetElementType() == parameter.GenericTypeArguments[0]
            || property.IsGenericType && parameter.IsGenericType && property.GetGenericTypeDefinition().FullName is "System.Collections.Generic.IReadOnlyList`1" or "System.Collections.Generic.IReadOnlyCollection`1"
            && parameter.GetGenericTypeDefinition().FullName == "System.Collections.Generic.IEnumerable`1" && property.GenericTypeArguments[0] == parameter.GenericTypeArguments[0];

    private bool IsCarried(Type owner, PropertyInfo property)
        => owner.GetConstructors(BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance).Any(c => IsMemberVisible(c) && !_kernel.ExplicitMembers.Contains(ConstructorKey(owner, c)) && Carried(owner, c).Any(pair => pair.Property.Name == property.Name));

    /// <summary>Whether a property only holds its value.</summary>
    private bool IsPlain(Type owner, PropertyInfo property)
        => owner.GetField($"<{property.Name}>k__BackingField", BindingFlags.NonPublic | BindingFlags.Instance | BindingFlags.DeclaredOnly) != null && _plain.IsRead(property) || KeepsFields(owner) && _plain.IsKept(property);

    /// <summary>Whether the properties of a class have their values in its fields: not where FerroUI is asked for them.</summary>
    private bool KeepsFields(Type owner) => !IsBound(owner) && !IsAsked(owner) && !IsBaseObject(owner);

    /// <summary>Whether a class or a structure is a record, which prints and compares what it holds.</summary>
    internal static bool IsRecord(Type owner)
        => owner.GetMethod("PrintMembers", BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance | BindingFlags.DeclaredOnly) != null;

    /// <summary>The values two objects of a class are compared by: what its constructors take, or all that a record holds.</summary>
    private List<PropertyInfo> ComparedBy(Type owner)
    {
        if (_table.Compared.TryGetValue(owner.FullName ?? "", out var names)) return [.. names.Replace("?", "").Split(' ').Select(name => owner.GetProperty(name) ?? throw new InvalidOperationException($"{owner.FullName} has no {name}"))];
        var all = owner.GetProperties(BindingFlags.Public | BindingFlags.Instance | BindingFlags.DeclaredOnly);
        var known = all.Where(p => IsCarried(owner, p) || IsRecord(owner) && p.GetGetMethod() != null && (IsPlain(owner, p) || KeepsFields(owner) && _plain.IsRead(p))).ToList();
        // A value somebody wrote by hand is one as well: without it different objects would be equal.
        return known.Count == 0 ? known : all.Where(p => known.Contains(p) || IsByHand(owner, p) && p.GetGetMethod() != null && p.GetIndexParameters().Length == 0).ToList();
    }

    /// <summary>Whether a class has an `Equals` of its own kind that does something: written by hand, or by the values it takes.</summary>
    private bool IsComparable(Type owner)
    {
        if (!owner.GetMethods(BindingFlags.Public | BindingFlags.Instance | BindingFlags.DeclaredOnly).Any(m => IsEqualsOf(owner, m))) return false;
        return _kernel.ExplicitMembers.Contains($"{GetTypeKey(owner)}::M:Equals`0({RuntimeKernelIndex.NormalizeType(FormatType(owner))})") || ComparedBy(owner).Count > 0;
    }

    private static bool IsEqualsOf(Type owner, MethodInfo m)
        => m.Name == "Equals" && m.GetParameters() is [var other] && IsItself(owner, other.ParameterType.IsByRef ? other.ParameterType.GetElementType()! : other.ParameterType);

    /// <summary>The body of a method that compares by value, or null.</summary>
    private string? FormatComparison(Type owner, MethodInfo m)
    {
        if (FormatLikeness(owner, m) is { } alike) return alike;
        var ps = m.GetParameters();
        string self = FormatType(owner);
        if (IsEqualsOf(owner, m) && ComparedBy(owner) is { Count: > 0 } values)
        {
            string other = Esc(ps[0].Name!);
            var compared = string.Join(" && ", values.Select(v => _table.Compared.GetValueOrDefault(owner.FullName ?? "")?.Split(' ').Contains(v.Name + "?") == true ? $"({Esc(v.Name)} ?? \"\") == ({other}.{Esc(v.Name)} ?? \"\")" : $"global::System.Collections.Generic.EqualityComparer<{FormatType(v.PropertyType)}>.Default.Equals({Esc(v.Name)}, {other}.{Esc(v.Name)})"));
            return owner.IsValueType ? $"=> {compared};" : $"=> {other} is not null && {compared};";
        }
        if (m.Name == "Equals" && ps is [{ ParameterType.FullName: "System.Object" }] && IsComparable(owner))
            return $"=> {Esc(ps[0].Name!)} is {self} known && Equals(known);";
        if (m.Name == "GetHashCode" && ps.Length == 0 && ComparedBy(owner) is { Count: > 0 } hashed)
            return hashed.Count <= 8 ? $"=> global::System.HashCode.Combine({string.Join(", ", hashed.Select(v => Esc(v.Name)))});"
                : $"=> global::System.HashCode.Combine({string.Join(", ", hashed.Take(7).Select(v => Esc(v.Name)))}, global::System.HashCode.Combine({string.Join(", ", hashed.Skip(7).Take(8).Select(v => Esc(v.Name)))}));";
        if (m.Name == "ToString" && ps.Length == 0 && IsRecord(owner))
        {
            const BindingFlags own = BindingFlags.Public | BindingFlags.Instance | BindingFlags.DeclaredOnly;
            var printed = owner.GetFields(own).Select(static f => f.Name).Concat(owner.GetProperties(own).Where(static p => p.GetIndexParameters().Length == 0 && p.GetGetMethod() != null).Select(static p => p.Name));
            return $"=> $\"{StripArity(owner.Name)} {{{{ {string.Join(", ", printed.Select(static name => $"{name} = {{{Esc(name)}}}"))} }}}}\";";
        }
        if (m.Name == "Deconstruct" && ps.Length > 0 && ps.All(p => PartOf(owner, p) != null))
            return $"{{ {string.Join(" ", ps.Select(p => $"{Esc(p.Name!)} = this.{Esc(PartOf(owner, p)!)};"))} }}";
        if (m.Name is "op_Equality" or "op_Inequality" && ps.Length == 2 && ps.All(p => IsItself(owner, p.ParameterType)) && IsComparable(owner))
        {
            string same = owner.IsValueType ? $"{Esc(ps[0].Name!)}.Equals({Esc(ps[1].Name!)})" : $"object.Equals({Esc(ps[0].Name!)}, {Esc(ps[1].Name!)})";
            return $"=> {(m.Name == "op_Inequality" ? "!" : "")}{same};";
        }
        return FormatIdentity(owner, m);
    }

    private static bool IsInteractive(Type? type)
    {
        for (; type != null; type = type.BaseType)
            if (type.FullName == ProjectionProfile.Current.Source.Namespace("Interactivity.Interactive")) return true;
        return false;
    }

    /// <summary>What compares a type of which no values are known: the fields of a value, the identity of an object.</summary>
    private string? FormatIdentity(Type owner, MethodInfo m)
    {
        var ps = m.GetParameters();
        if (owner.IsInterface || HasAttr(owner, "System.Runtime.CompilerServices.IsByRefLikeAttribute")) return null;
        if (m.Name is "op_Equality" or "op_Inequality" && ps.Length == 2 && ps.All(p => p.ParameterType == owner))
            return $"=> {(m.Name == "op_Inequality" ? "!" : "")}object.Equals({Esc(ps[0].Name!)}, {Esc(ps[1].Name!)});";
        if (FieldComparison(owner, m) is { } fields) return fields;
        if (m.IsStatic || !(IsEqualsOf(owner, m) || m.Name == "Equals" && ps is [{ ParameterType.FullName: "System.Object" }])) 
            return !m.IsStatic && m.Name == "GetHashCode" && ps.Length == 0 ? "=> base.GetHashCode();" : null;
        return owner.IsValueType ? $"=> base.Equals((object){Esc(ps[0].Name!)});" : $"=> ReferenceEquals(this, {Esc(ps[0].Name!)});";
    }

    /// <summary>A public property of a class or its base classes that an interface asks for with another type.</summary>
    private static PropertyInfo? Answering(Type owner, PropertyInfo asked)
    {
        for (var type = owner; type != null; type = type.BaseType)
            if (type.GetProperties(Declared).FirstOrDefault(p => p.Name == asked.Name && p.GetIndexParameters().Length == 0 && p.GetGetMethod(true) is { IsPublic: true } or { IsFamily: true } or { IsFamilyOrAssembly: true }) is { } found)
                return asked.PropertyType.IsAssignableFrom(found.PropertyType) ? found : null;
        return null;
    }

    private MethodInfo? Answering(Type owner, MethodInfo asked)
    {
        if (asked.IsGenericMethod) return null;
        var types = asked.GetParameters().Select(p => FormatType(p.ParameterType)).ToArray();
        for (var type = owner; type != null; type = type.BaseType)
            if (type.GetMethods(BindingFlags.Public | BindingFlags.Instance | BindingFlags.DeclaredOnly).FirstOrDefault(m => m.Name == asked.Name && !m.IsGenericMethod && m.GetParameters().Select(p => FormatType(p.ParameterType)).SequenceEqual(types)) is { } found)
                return found.ReturnType == asked.ReturnType || !found.ReturnType.IsValueType && asked.ReturnType.IsAssignableFrom(found.ReturnType) ? found : null;
        return null;
    }

    /// <summary>The constructor of the base class that takes most of the same parameters.</summary>
    private string FormatCarryingBaseCall(Type baseType, ConstructorInfo c)
    {
        if (baseType == null || baseType.FullName == "System.Object") return "";
        var known = c.GetParameters().ToDictionary(p => p.Name!, p => p, StringComparer.OrdinalIgnoreCase);
        string? Given(ParameterInfo p) => known.TryGetValue(p.Name!, out var own) && p.ParameterType.IsAssignableFrom(own.ParameterType) ? Esc(own.Name!) : Above(c, p);
        var best = baseType.GetConstructors(BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance)
            .Where(b => (b.IsPublic || b.IsFamily || b.IsFamilyOrAssembly) && b.GetParameters() is { Length: > 0 } ps
                && ps.All(p => Given(p) != null))
            .MaxBy(b => b.GetParameters().Length);
        // What a collection is made of, whatever its name.
        if (best is null && c.GetParameters() is [{ ParameterType.IsGenericType: true } items]
            && baseType.GetConstructors(BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance)
                .Any(b => (b.IsPublic || b.IsFamily || b.IsFamilyOrAssembly) && b.GetParameters() is [{ ParameterType.IsGenericType: true } held] && held.ParameterType == items.ParameterType))
            return $" : base({Esc(items.Name!)})";
        return best is null ? FormatBaseCtorCall(baseType) : $" : base({string.Join(", ", best.GetParameters().Select(Given))})";
    }

    /// <summary>Whether a class that comes from the original as it is has no constructor another class could chain to without arguments of its own.</summary>
    private bool IsClosed(Type? t) => t != null && t.GetConstructors(BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance) is { Length: > 0 } all && (_kernel.LinkedTypes.Contains(GetTypeKey(t)) || Parts.Contains(GetTypeKey(t)) || Array.Exists(all, IsLeft)) && all.All(static c => !(c.IsPublic || c.IsFamily || c.IsFamilyOrAssembly) && c.GetParameters().Length > 0);

    private string FormatBaseCtorCall(Type? baseType)
    {
        if (baseType == null || baseType.FullName == "System.Object")
            return "";
        if (Binder?.IsOwned(baseType) == true) return " : base(0ul)";
        const BindingFlags flags = BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance | BindingFlags.DeclaredOnly;
        var ctors = baseType.GetConstructors(flags)
            .Where(c => c.IsPublic || c.IsFamily || c.IsFamilyOrAssembly)
            .OrderBy(c => c.GetParameters().Length)
            .ToList();
        if (ctors.Count == 0)
            return "";
        var best = ctors[0];
        var ps = best.GetParameters();
        if (ps.Length == 0) return "";
        var args = string.Join(", ", ps.Select(p =>
        {
            if (p.ParameterType.IsByRef)
                return $"out _";
            return $"({FormatType(p.ParameterType)})default!";
        }));
        return $" : base({args})";
    }

    /// <summary>The class a style key is of: the only type the getter names.</summary>
    private string StyleKeyOf(Type owner, MethodInfo getter)
    {
        using var image = new System.Reflection.PortableExecutable.PEReader(File.OpenRead(owner.Assembly.Location));
        var reader = System.Reflection.Metadata.PEReaderExtensions.GetMetadataReader(image);
        var method = reader.GetMethodDefinition((System.Reflection.Metadata.MethodDefinitionHandle)System.Reflection.Metadata.Ecma335.MetadataTokens.EntityHandle(getter.MetadataToken));
        var code = System.Reflection.Metadata.PEReaderExtensions.GetMethodBody(image, method.RelativeVirtualAddress).GetILBytes()!;
        const byte LoadToken = 0xD0;
        int at = Array.IndexOf(code, LoadToken);
        if (at < 0) return FormatType(owner);
        var named = System.Reflection.Metadata.Ecma335.MetadataTokens.EntityHandle(BitConverter.ToInt32(code, at + 1));
        // The control whose look another one has is one of the same assembly.
        var type = reader.GetTypeDefinition((System.Reflection.Metadata.TypeDefinitionHandle)named);
        return FormatType(owner.Assembly.GetType($"{reader.GetString(type.Namespace)}.{reader.GetString(type.Name)}", throwOnError: true)!);
    }

    private void EmitProperty(
        StringBuilder sb,
        Type owner,
        PropertyInfo p,
        MethodInfo? getter,
        MethodInfo? setter,
        bool gVis,
        bool sVis,
        string indent,
        bool isInterface,
        bool isStruct,
        bool isReadOnlyStruct,
        bool derivesBaseObject,
        Dictionary<string, FieldInfo> frameworkPropFields)
    {
        EmittedMembers++;
        var primary = gVis ? getter! : setter!;
        var propType = TypeOf(p);
        var idx = p.GetIndexParameters();
        bool isIndexer = idx.Length > 0;
        bool isStatic = primary.IsStatic;
        bool isInitOnly = setter != null && IsInitOnlySetter(setter);
        var known = _facts.Values.GetValueOrDefault($"{owner.FullName}.{p.Name}");
        string Initial() => known is null ? isStatic && IsToken(p.PropertyType) ? " = new();" : "" : $" = {known};";

        var propVis = MoreAccessible(gVis ? getter : null, sVis ? setter : null);
        var mods = new List<string>();
        if (!isInterface || propVis == "internal") mods.Add(propVis);
        if (isStatic) mods.Add("static");

        if (!isInterface && !isStatic && !isStruct)
        {
            AppendInheritanceModifiers(mods, owner, primary);
        }
        else if (isInterface && isStatic && primary.IsAbstract)
        {
            mods.Add("abstract");
        }

        string header = isIndexer
            ? $"{string.Join(" ", mods)} {propType} this[{FormatParameters(idx)}]"
            : $"{string.Join(" ", mods)} {propType} {Esc(p.Name)}";

        int attributesAt = sb.Length;
        EmitAttributes(sb, p, indent);
        if (HasAttr(p, "System.Runtime.CompilerServices.RequiredMemberAttribute")) header = header[..propVis.Length] + " required" + header[propVis.Length..];
        bool isAbstractMember = !isInterface && mods.Contains("abstract");
        if (isInterface || isAbstractMember)
        {
            var accs = new List<string>();
            var refuses = isInterface ? Absent(owner, p.Name) : null;
            string Does(MethodInfo accessor, string word) => refuses != null ? $"{word} => {refuses};" : isInterface && !accessor.IsAbstract ? $"{word} {DefaultOf(owner, accessor)}" : word + ";";
            if (gVis) accs.Add(AccessorPrefix(getter!, propVis) + Does(getter!, "get"));
            if (sVis) accs.Add(AccessorPrefix(setter!, propVis) + Does(setter!, isInitOnly ? "init" : "set"));
            sb.AppendLine($"{indent}{header} {{ {string.Join(" ", accs)} }}");
            return;
        }

        if (PlatformOf(owner)?.Name == p.Name)
        {
            sb.AppendLine($"{indent}{header} {{ get; }}");
            return;
        }

        // One of the base class for more callers, or one of a source, which is written as it is there.
        if (!isIndexer && (!isStatic && Shows(owner, primary) || IsLeft(p) && owner.GetField($"<{p.Name}>k__BackingField", BindingFlags.NonPublic | BindingFlags.Instance | BindingFlags.Static) is null) && (gVis ? Plain(owner, getter!) : "") is { } shown && (sVis ? Plain(owner, setter!) : "") is { } given)
        {
            sb.AppendLine($"{indent}{header} {{ {(gVis ? $"{AccessorPrefix(getter!, propVis)}get {shown} " : "")}{(sVis ? $"{AccessorPrefix(setter!, propVis)}set {given} " : "")}}}");
            return;
        }

        if (!isIndexer && !frameworkPropFields.ContainsKey(p.Name) && NowNamed(owner, p) is { } now)
        {
            sb.AppendLine($"{indent}{header} {{ {(gVis ? $"{AccessorPrefix(getter!, propVis)}get => {now}; " : "")}{(sVis ? $"{AccessorPrefix(setter!, propVis)}set => {now} = value; " : "")}}}");
            return;
        }

        if (TableGetter(owner, p) is { } inTable)
        {
            sb.AppendLine($"{indent}{header} {inTable}");
            return;
        }

        // What FerroUI has at a place of the object, or above it in a tree, is read there: no handle is made for it.
        if (!isIndexer && !isStatic && Placed(owner, p, propType, sVis) is { } placed)
        {
            sb.AppendLine($"{indent}{header} {{ {AccessorPrefix(getter!, propVis)}get => {placed.Read}; {(sVis ? $"{AccessorPrefix(setter!, propVis)}set {placed.Write} " : "")}}}");
            return;
        }

        // A class of many values, as the known colors and their brushes, makes the ones that are asked for: the first one waits for no other.
        if (isStatic && !sVis && known != null && (p.PropertyType.IsValueType || known.StartsWith("new ", StringComparison.Ordinal))
            && owner.GetProperties(BindingFlags.Public | BindingFlags.Static).Count(one => _facts.Values.ContainsKey($"{owner.FullName}.{one.Name}")) > 16)
        {
            sb.AppendLine(p.PropertyType.IsValueType ? $"{indent}{header} => {known};" : $"{indent}{header} => field ?? global::System.Threading.Interlocked.CompareExchange(ref field, {known}, null) ?? field;");
            return;
        }

        // A collection that is no property itself: FerroUI has the parts, and gets the changes from the first time it is asked for.
        if (_table.Parts.GetValueOrDefault(owner.FullName ?? "") == p.Name && !frameworkPropFields.ContainsKey(p.Name))
        {
            var part = FormatType(p.PropertyType.GetGenericArguments()[0]);
            sb.AppendLine($"{indent}{header} {{ get {{ if (_parts is {{ }} known) return known; var parts = global::{_profile.Source.Namespace("Media.MediaParts")}.Take(this, null, new global::{_profile.Source.Namespace($"Collections.{_profile.Source.TypePrefix}List")}<{part}> {{ ResetBehavior = global::{_profile.Source.Namespace("Collections.ResetBehavior")}.Remove }}); parts.Validator = new global::{_profile.Source.Namespace("Media.MediaParts")}.Taking<{part}>(this); return _parts = parts; }} }}");
            sb.AppendLine($"{indent}private {propType} _parts;");
            return;
        }

        // Smart framework property backing when `<PropName>Property` exists on this type
        if (!isIndexer && !isStatic && derivesBaseObject && frameworkPropFields.TryGetValue(p.Name, out var apField)
            && IsCompatibleFrameworkProperty(apField.FieldType, p.PropertyType))
        {
            if (apField.FieldType.Name == "DirectProperty`2" && _table.Parts.GetValueOrDefault(owner.FullName ?? "") == p.Name)
            {
                sb.AppendLine($"{indent}{header} {{ get => _parts; set => SetAndRaise({apField.Name}, ref _parts, value); }}");
                sb.AppendLine($"{indent}private {propType} _parts;");
                return;
            }
            var gPart = gVis ? $"{AccessorPrefix(getter!, propVis)}get => GetValue({apField.Name}); " : "";
            var sPart = sVis ? $"{AccessorPrefix(setter!, propVis)}{(isInitOnly ? "init" : "set")} => SetValue({apField.Name}, value); " : "";
            sb.AppendLine($"{indent}{header} {{ {gPart}{sPart}}}");
            return;
        }

        if (!isIndexer && !sVis && !IsBound(owner) && Binder?.Net(owner, getter!, p.Name) is { } net)
        {
            sb.AppendLine($"{indent}{header} {{ get {net} }}");
            return;
        }
        if (!isIndexer && !sVis && !IsBound(owner) && Binder?.OfItems(owner, p) is { } ofItems)
        {
            sb.AppendLine($"{indent}{header} {{ get {ofItems} }}");
            return;
        }
        if (!isIndexer && !IsBound(owner) && KeptProperty(owner, p, Initial()) is { } more)
        {
            if (more.Field.Length > 0) sb.AppendLine(indent + more.Field);
            sb.AppendLine($"{indent}{header} {more.Accessors}");
            return;
        }
        if (!isIndexer && !isStatic && !isStruct && !IsBound(owner) && EmitHeld(sb, owner, p, header, indent)) return;
        if (isStatic && Asks(owner, p.Name, []) is { } listed)
        {
            sb.AppendLine($"{indent}{header} => new{listed};");
            return;
        }
        if (!isIndexer && gVis && IsBound(owner) && Binder!.Mirrored(owner, p, out var mirror) is { } mirrored)
        {
            sb.Insert(attributesAt, string.Concat(mirrored.Select(one => indent + one + Environment.NewLine)));
            sb.AppendLine($"{indent}{header} => {mirror};");
            return;
        }
        if (IsBound(owner) && (gVis ? Binder!.Getter(owner, p) : "") is { } read && (sVis ? Binder!.Setter(owner, p) : "") is { } write)
        {
            // Before the attributes, which are those of the property.
            sb.Insert(attributesAt, string.Concat(Binder!.KeptMembers(owner, p, ref read).Select(kept => indent + kept + Environment.NewLine)));
            if (sVis && IsTold(owner) && write.StartsWith("{ ", StringComparison.Ordinal)) write = $"{{ if (global::System.Collections.Generic.EqualityComparer<{propType}>.Default.Equals({Esc(p.Name)}, value)) return; {write[2..^2]} {Tells(owner, Esc(p.Name))} }}";
            sb.AppendLine($"{indent}{header} {{ {(gVis ? $"{AccessorPrefix(getter!, propVis)}get {read} " : "")}{(sVis ? $"{AccessorPrefix(setter!, propVis)}{(isInitOnly ? "init" : "set")} {write} " : "")}}}");
            return;
        }

        if (!isIndexer && IsNumbered(owner, p, gVis ? getter : null, sVis ? setter : null, out var asks, out var does))
        {
            sb.AppendLine($"{indent}{header} {{ {(gVis ? $"{AccessorPrefix(getter!, propVis)}get {asks} " : "")}{(sVis ? $"{AccessorPrefix(setter!, propVis)}set {does} " : "")}}}");
            return;
        }

        if (IsBound(owner)) Missing(owner, isIndexer ? "this[]" : p.Name, "");
        if (isStatic && !sVis && known is null && IsCalled(owner) && Binder!.Getter(owner, p) is { } asked)
        {
            sb.AppendLine($"{indent}{header} {{ get {asked} }}");
            return;
        }
        if (isStatic && !sVis && known is null && !IsPlain(owner, p) && Plain(owner, getter!) is { } said)
        {
            sb.AppendLine($"{indent}{header} {{ get {said} }}");
            return;
        }
        if (!isStruct && !isIndexer && !isStatic && !(getter != null && IsPlain(owner, p)) && (gVis ? Plain(owner, getter!) : "") is { } reading && (sVis ? Plain(owner, setter!) : "") is { } writing)
        {
            sb.AppendLine($"{indent}{header} {{ {(gVis ? $"{AccessorPrefix(getter!, propVis)}get {reading} " : "")}{(sVis ? $"{AccessorPrefix(setter!, propVis)}{(isInitOnly ? "init" : "set")} {writing} " : "")}}}");
            return;
        }

        // What a pattern has, FerroUI's peers answer by one function: none for each of them and each class.
        if (gVis && !sVis && OfPeer(owner, p, p.PropertyType, []) is { } ofFerro)
        {
            sb.AppendLine($"{indent}{header} {{ get {ofFerro} }}");
            return;
        }
        if ((_table.Views.ContainsKey(owner.FullName ?? "") ? !sVis || !IsPlain(owner, p) : !isIndexer && !IsPlain(owner, p)) && IsAsked(owner) && Binder is { } peers && (gVis ? peers.Getter(owner, p) : "") is { } peerReads && (sVis ? peers.Setter(owner, p) : "") is { } peerWrites)
        {
            sb.AppendLine($"{indent}{header} {{ {(gVis ? $"{AccessorPrefix(getter!, propVis)}get {peerReads} " : "")}{(sVis ? $"{AccessorPrefix(setter!, propVis)}set {peerWrites} " : "")}}}");
            return;
        }
        if (!IsPlain(owner, p) && !(isStatic && known != null) || isIndexer || isStatic && known is null && !IsToken(p.PropertyType) || !isStatic && !isInterface && !getter!.IsAbstract && IsPlain(owner, p) && !sVis && !IsFilled(owner, p) && !IsLeft(p)) Guess(owner, isIndexer ? "this[]" : p.Name);
        if (isStruct || isIndexer || isStatic)
        {
            bool cannotAutoProp = (isReadOnlyStruct && !isStatic && !(sVis ? isInitOnly && IsPlain(owner, p) : IsPlain(owner, p) || IsCarried(owner, p)))
                || (isStruct && !isStatic && p.PropertyType == owner)
                || HasAttr(p.PropertyType, "System.Runtime.CompilerServices.IsByRefLikeAttribute") && !HasAttr(owner, "System.Runtime.CompilerServices.IsByRefLikeAttribute");
            if (cannotAutoProp)
            {
                var gPart = gVis ? $"{AccessorPrefix(getter!, propVis)}get => default!; " : "";
                var sPart = sVis ? $"{AccessorPrefix(setter!, propVis)}{(isInitOnly ? "init" : "set")} {{ }} " : "";
                sb.AppendLine($"{indent}{header} {{ {gPart}{sPart}}}");
            }
            else if (!isIndexer)
            {
                var gPart = gVis ? $"{AccessorPrefix(getter!, propVis)}get; " : "";
                var sPart = sVis ? $"{AccessorPrefix(setter!, propVis)}{(isInitOnly ? "init" : "set")}; " : "";
                if (!gVis && sVis)
                    sb.AppendLine($"{indent}{header} {{ {AccessorPrefix(setter!, propVis)}{(isInitOnly ? "init" : "set")} {{ }} }}");
                else
                    sb.AppendLine($"{indent}{header} {{ {gPart}{sPart}}}{(isStatic ? Initial() : "")}");
            }
            else
            {
                var gPart = gVis ? $"{AccessorPrefix(getter!, propVis)}get => default!; " : "";
                var sPart = sVis ? $"{AccessorPrefix(setter!, propVis)}{(isInitOnly ? "init" : "set")} {{ }} " : "";
                sb.AppendLine($"{indent}{header} {{ {gPart}{sPart}}}");
            }
            return;
        }

        // Regular class property with real backing storage (or get-only default)
        if (gVis && sVis)
        {
            var gPre = AccessorPrefix(getter!, propVis);
            var sPre = AccessorPrefix(setter!, propVis);
            sb.AppendLine($"{indent}{header} {{ {gPre}get; {sPre}{(isInitOnly ? "init" : "set")}; }}{Initial()}");
        }
        else if (gVis)
        {
            // What a class says of itself, or what its base class does.
            var body = IsCarried(owner, p) || IsPlain(owner, p) ? "get;"
                : p.Name == "EqualityContract" ? $"get => typeof({FormatType(owner)});"
                : p.Name == "StyleKeyOverride" ? $"get => typeof({StyleKeyOf(owner, getter!)});"
                : mods.Contains("override") && FindVirtualBaseSlot(owner, getter!) is { IsAbstract: false } ? $"get => base.{Esc(p.Name)};"
                : Absent(owner) is { } absent ? $"get => {absent};"
                : $"get => {(known is null || known.StartsWith("new", StringComparison.Ordinal) ? "default!" : known)};";
            sb.AppendLine($"{indent}{header} {{ {AccessorPrefix(getter!, propVis)}{body} }}{(body == "get;" ? Initial() : "")}");
        }
        else
        {
            sb.AppendLine($"{indent}{header} {{ {AccessorPrefix(setter!, propVis)}{(isInitOnly ? "init" : "set")} {{ }} }}");
        }
    }

    private void EmitEvent(
        StringBuilder sb,
        Type owner,
        EventInfo e,
        MethodInfo adder,
        string indent,
        bool isInterface,
        bool isStruct,
        bool isReadOnlyStruct,
        bool derivesInteractive,
        Dictionary<string, FieldInfo> routedEventFields)
    {
        EmittedMembers++;
        EmitAttributes(sb, e, indent);
        var vis = GetMethodVisibility(adder);
        var eType = TypeOf(e);
        var mods = new List<string>();
        if (!isInterface || vis == "internal") mods.Add(vis);
        if (adder.IsStatic) mods.Add("static");
        if (!isInterface && !adder.IsStatic && !isStruct)
            AppendInheritanceModifiers(mods, owner, adder);

        if (isInterface || mods.Contains("abstract"))
        {
            sb.AppendLine($"{indent}{string.Join(" ", mods)} event {eType} {Esc(e.Name)};");
            return;
        }

        if (!adder.IsStatic && derivesInteractive && routedEventFields.TryGetValue(e.Name, out var reField))
        {
            sb.AppendLine($"{indent}{string.Join(" ", mods)} event {eType} {Esc(e.Name)} {{ add => AddHandler({reField.Name}, value); remove => RemoveHandler({reField.Name}, value); }}");
            return;
        }

        // The routed event of another class.
        if (Binder?.Net(owner, adder, e.Name) is { } accessors)
        {
            sb.AppendLine($"{indent}{string.Join(" ", mods)} event {eType} {Esc(e.Name)} {accessors}");
            return;
        }

        if (!adder.IsStatic && Said(owner, e, eType, string.Join(" ", mods), indent) is { } said)
        {
            sb.Append(said);
            return;
        }

        var names = e.EventHandlerType!.FullName == "System.ComponentModel.PropertyChangedEventHandler" && _table.Owned.Contains(owner.FullName!);
        if (!adder.IsStatic && (names || (e.EventHandlerType.FullName == "System.EventHandler" || e.EventHandlerType.IsGenericType && e.EventHandlerType.GetGenericArguments() is [{ FullName: "System.EventArgs" }]) && (IsBaseObject(owner) || AbiBinder.IsPeer(owner)) && IsAsked(owner)) && Binder!.Event(owner, e) is { } raised)
        {
            sb.Append(Heard(e.Name, eType, string.Join(" ", mods), raised, names ? "Named" : e.EventHandlerType.IsGenericType ? "RaisedWith" : "Raised", indent));
            return;
        }

        if (isReadOnlyStruct && !adder.IsStatic)
        {
            sb.AppendLine($"{indent}{string.Join(" ", mods)} event {eType} {Esc(e.Name)} {{ add {{ }} remove {{ }} }}");
            return;
        }

        if (IsLeft(e) && !IsCompilerGenerated(adder) && _plain.Body(adder) is { } adds && _plain.Body(e.RemoveMethod!) is { } removes)
        {
            sb.AppendLine($"{indent}{string.Join(" ", mods)} event {eType} {Esc(e.Name)} {{ add {Official(adds)} remove {Official(removes)} }}");
            return;
        }

        // Who raises it is not in the API, but may be in the table, and is in a source that has it.
        if (!(IsLeft(e) && IsCompilerGenerated(adder)) && !_table.Net.Any(body => body.Key.StartsWith(owner.FullName + ".", StringComparison.Ordinal) && body.Value.Contains($" {e.Name}?.Invoke(", StringComparison.Ordinal))) Guess(owner, e.Name);
        sb.AppendLine($"{indent}{string.Join(" ", mods)} event {eType} {Esc(e.Name)};");
    }

    /// <summary>An event FerroUI raises by a function that subscribes to it, from its first handler on.</summary>
    private static string Heard(string name, string type, string modifiers, string function, string by, string indent)
    {
        var held = $"_{char.ToLowerInvariant(name[0])}{name[1..]}";
        return $"{indent}private global::FerroUI.DotNet.Interop.FerroEvent {held};{Environment.NewLine}"
            + $"{indent}{modifiers} unsafe event {type} {Esc(name)} {{ add => global::FerroUI.DotNet.Interop.FerroEvent.{(by == "Named" ? "OfNames" : "Of")}(ref {held}, this, FerroHandle, &FerroAbi.{function}).{by} += value; remove {{ if ({held} != null) {held}.{by} -= value; }} }}{Environment.NewLine}";
    }

    internal static bool IsBaseObject(Type? type)
    {
        for (; type != null; type = type.BaseType)
            if (type.FullName == ProjectionProfile.Current.Source.BaseObjectFullName) return true;
        return false;
    }

    private void EmitMethod(
        StringBuilder sb,
        Type owner,
        MethodInfo m,
        string indent,
        bool isInterface,
        bool isStruct,
        bool isReadOnlyStruct,
        Dictionary<string, FieldInfo> frameworkPropFields)
    {
        EmittedMembers++;
        if (EmitImport(sb, m, indent)) return;
        var vis = GetMethodVisibility(m);
        var mods = new List<string>();
        if (!isInterface || vis == "internal") mods.Add(vis);
        if (m.IsStatic) mods.Add("static");
        if (!isInterface && !m.IsStatic)
        {
            if (isStruct)
            {
                if (IsReuseSlotOverride(owner, m)) mods.Add("override");
            }
            else
            {
                AppendInheritanceModifiers(mods, owner, m);
                if (mods.Contains("override"))
                {
                    var baseSlot = FindVirtualBaseSlot(owner, m);
                    if (baseSlot != null)
                    {
                        mods[0] = baseSlot.IsFamilyOrAssembly && !baseSlot.Module.Assembly.GetName().Name!.StartsWith(_profile.Source.AssemblyPrefix, StringComparison.Ordinal) ? "protected" : GetMethodVisibility(baseSlot);
                    }
                }
            }
        }
        else if (isInterface && m.IsStatic && m.IsAbstract)
        {
            mods.Add("abstract");
        }

        _isOverride = mods.Contains("override");
        var ret = WithNames(TypeOf(m.ReturnParameter), m.ReturnParameter.GetCustomAttributesData());
        var (genParams, genConstraints) = FormatMethodGenericParams(m);
        // C# forbids generic constraints on `override` methods (except class/struct, which are inherited)
        if (mods.Contains("override")) genConstraints = "";
        var ps = m.GetParameters();
        var pars = FormatParameters(ps);
        _isOverride = false;
        bool isExt = m.IsStatic && owner.IsAbstract && owner.IsSealed && HasAttr(m, "System.Runtime.CompilerServices.ExtensionAttribute") && ps.Length > 0;
        if (isExt) pars = "this " + pars;

        string sig = $"{string.Join(" ", mods)} {ret} {Esc(m.Name)}{genParams}({pars}){genConstraints}";
        EmitAttributes(sb, m, indent);
        if (isInterface || mods.Contains("abstract"))
        {
            if (isInterface && !m.IsAbstract)
                sb.AppendLine($"{indent}{sig} {DefaultOf(owner, m)}");
            else
                sb.AppendLine($"{indent}{sig}{(isInterface && Absent(owner, m.Name) is { } refuses ? " => " + refuses : "")};");
            return;
        }
        if (IsLeft(m) && Plain(owner, m) is { } same)
        {
            sb.AppendLine($"{indent}{sig} {same}");
            return;
        }

        if ((Shaped(owner, m) ?? Turned(owner, m) ?? Drawn(owner, m) ?? Numbered(owner, m) ?? Binder?.Net(owner, m) ?? OfTable(owner, m) ?? AtPlace(m) ?? TableMethod(owner, m) ?? Combines(owner, m) ?? Beside(owner, m) ?? Binder?.Fed(owner, m)) is { } net)
        {
            sb.AppendLine($"{indent}{sig} {net}");
            return;
        }

        if (Kept(owner, m) is { } held)
        {
            sb.AppendLine($"{indent}{sig} {held}");
            return;
        }

        if (Way(owner, m) is { } way)
        {
            sb.AppendLine($"{indent}{sig} {way}");
            return;
        }

        if (IsBound(owner) && (Walk(owner, m) ?? Binder!.Comparison(owner, m) ?? Binder.Method(owner, m)) is { } called)
        {
            sb.AppendLine($"{indent}{sig} {Binder!.Unless(owner, m, called)}");
            return;
        }

        if ((Converting(owner, m) ?? ToText(owner, m) ?? Containing(owner, m)) is { } said)
        {
            sb.AppendLine($"{indent}{sig} {said}");
            return;
        }

        if (TextConverter(owner, m) is { } converter)
        {
            sb.AppendLine($"{indent}{sig} {converter}");
            return;
        }

        // Smart attached property GetX / SetX forwarding!
        if (m.IsStatic && ps.Length == 1 && m.Name.StartsWith("Get", StringComparison.Ordinal) && IsBaseObject(ps[0].ParameterType))
        {
            var pn = m.Name[3..];
            if (frameworkPropFields.TryGetValue(pn, out var ap) && IsCompatibleFrameworkProperty(ap.FieldType, m.ReturnType))
            {
                var cast = StripArity(ap.FieldType.Name) == _profile.Source.TypePrefix + "Property" ? $"({ret})" : "";
                sb.AppendLine($"{indent}{sig} {Checked(m, $"{cast}{Esc(ps[0].Name ?? "element")}.GetValue({ap.Name}){(cast.Length > 0 ? "!" : "")}")}");
                return;
            }
        }
        if (m.IsStatic && ps.Length == 2 && m.Name.StartsWith("Set", StringComparison.Ordinal) && IsBaseObject(ps[0].ParameterType) && m.ReturnType.FullName == "System.Void")
        {
            var pn = m.Name[3..];
            if (frameworkPropFields.TryGetValue(pn, out var ap) && IsCompatibleFrameworkProperty(ap.FieldType, ps[1].ParameterType))
            {
                sb.AppendLine($"{indent}{sig} {Checked(m, $"{Esc(ps[0].Name ?? "element")}.SetValue({ap.Name}, {Esc(ps[1].Name ?? "value")})")}");
                return;
            }
        }

        // The handlers of an attached event.
        if (m.IsStatic && !m.IsGenericMethod && ps.Length == 2 && IsInteractive(ps[0].ParameterType)
            && m.Name.EndsWith("Handler", StringComparison.Ordinal) && (m.Name.StartsWith("Add", StringComparison.Ordinal) || m.Name.StartsWith("Remove", StringComparison.Ordinal)))
        {
            var verb = m.Name.StartsWith("Add", StringComparison.Ordinal) ? "Add" : "Remove";
            if (owner.GetField(m.Name[verb.Length..^"Handler".Length] + "Event", BindingFlags.Public | BindingFlags.Static) is { } routed)
            {
                sb.AppendLine($"{indent}{sig} => {Esc(ps[0].Name!)}.{verb}Handler({routed.Name}, {Esc(ps[1].Name!)});");
                return;
            }
        }

        if (Binder?.Extension(m) is { } ofObject)
        {
            sb.AppendLine($"{indent}{sig} {ofObject}");
            return;
        }
        if (_table.Extends.ContainsKey(owner.FullName ?? "")) Binder!.Unbound.Add($"{owner.FullName}.{Signature(m)}: {Binder.Why}");

        if ((IsCalled(owner) || m.IsStatic && IsConverter(owner)) && Binder!.Method(owner, m) is { } asked)
        {
            sb.AppendLine($"{indent}{sig} {asked}");
            return;
        }

        if (OfType(owner, m) is { } typed)
        {
            sb.AppendLine($"{indent}{sig} {typed}");
            return;
        }

        if (Plain(owner, m) is { } plain)
        {
            sb.AppendLine($"{indent}{sig} {plain}");
            return;
        }

        if (Served(owner, m) is { } served)
        {
            sb.AppendLine($"{indent}{sig} {served}");
            return;
        }

        if (OfPeer(owner, m, m.ReturnType, ps) is { } ofFerro)
        {
            sb.AppendLine($"{indent}{sig} {ofFerro}");
            return;
        }

        if (IsAsked(owner) && Binder?.Method(owner, m) is { } ofPeer)
        {
            sb.AppendLine($"{indent}{sig} {ofPeer}");
            return;
        }

        if (m.Name != "Dispose" && Absent(owner) is { } absent)
        {
            sb.AppendLine($"{indent}{sig} => {absent};");
            return;
        }

        if ((Raises(owner, m) ?? (!isStruct && !mods.Contains("override") ? Raising(owner, m) : null)) is { } raises)
        {
            sb.AppendLine($"{indent}{sig} {raises}");
            return;
        }

        // Chain generated non-abstract overrides directly to base so derived controls
        // never swallow Runtime Kernel hooks (OnPropertyChanged, MeasureOverride, ArrangeOverride, OnClick, etc.).
        if (!isStruct && mods.Contains("override") && !m.IsGenericMethod && FormatComparison(owner, m) is null)
        {
            var baseSlot = FindExactVirtualBaseSlot(owner, m);
            Guess(owner, Signature(m));
            if (baseSlot != null && !baseSlot.IsAbstract
                && baseSlot.ReturnType.FullName == m.ReturnType.FullName
                && ps.All(p => !p.ParameterType.IsByRef || p.IsOut))
            {
                var callArgs = string.Join(", ", ps.Select((p, idx) =>
                {
                    var pname = Esc(string.IsNullOrEmpty(p.Name) ? $"arg{idx}" : p.Name);
                    if (p.IsOut && p.ParameterType.IsByRef) return $"out {pname}";
                    return pname;
                }));
                if (m.ReturnType.FullName == "System.Void")
                {
                    sb.AppendLine($"{indent}{sig} {{ base.{Esc(m.Name)}({callArgs}); }}");
                    return;
                }
                sb.AppendLine($"{indent}{sig} {{ return base.{Esc(m.Name)}({callArgs}); }}");
                return;
            }
        }

        if (FormatComparison(owner, m) is null || FormatComparison(owner, m) == FormatIdentity(owner, m) && FieldComparison(owner, m) is null && _plain.Body(m) is null) Guess(owner, Signature(m));
        sb.AppendLine($"{indent}{sig} {FormatComparison(owner, m) ?? Missing(owner, $"{m.Name}({string.Join(",", m.GetParameters().Select(static p => p.ParameterType.Name))})", FormatDefaultBody(m))}");
    }

    private void EmitOperator(StringBuilder sb, Type owner, MethodInfo m, string opTok, string indent)
    {
        EmittedMembers++;
        var ret = WithNames(TypeOf(m.ReturnParameter), m.ReturnParameter.GetCustomAttributesData());
        var pars = FormatParameters(m.GetParameters());
        sb.AppendLine($"{indent}public static {ret} operator {opTok}({pars}) {Order(owner, m) ?? (IsBound(owner) ? Binder!.Operator(owner, m) : null) ?? Plain(owner, m) ?? FormatComparison(owner, m) ?? Unknown(owner, m) ?? Missing(owner, $"{m.Name}({string.Join(",", m.GetParameters().Select(static p => p.ParameterType.Name))})", FormatDefaultBody(m))}");
    }

    private void EmitConversionOperator(StringBuilder sb, Type owner, MethodInfo m, string indent)
    {
        EmittedMembers++;
        var kw = m.Name == "op_Implicit" ? "implicit" : "explicit";
        var ret = WithNames(TypeOf(m.ReturnParameter), m.ReturnParameter.GetCustomAttributesData());
        var pars = FormatParameters(m.GetParameters());
        sb.AppendLine($"{indent}public static {kw} operator {ret}({pars}) {Binder?.Conversion(owner, m) ?? Plain(owner, m) ?? (_plain.Body(m) is { } official ? Official(official) : null) ?? Unknown(owner, m) ?? Missing(owner, $"{m.Name}({m.GetParameters()[0].ParameterType.Name}):{m.ReturnType.Name}", FormatDefaultBody(m))}");
    }

    private void EmitMissingInterfaceImplementations(StringBuilder sb, Type t, string indent, (Type Interface, MethodInfo? Member)? only = null)
    {
        bool Counts(MethodInfo member) => only is not { } one ? IsMemberVisible(member) : one.Member is null ? !IsInternal(member) || IsMemberVisible(member) : one.Member == member;
        var allPublicMethods = new HashSet<string>(StringComparer.Ordinal);
        var allPublicProps = new Dictionary<string, (bool HasGet, bool HasSet)>(StringComparer.Ordinal);
        var allPublicEvents = new HashSet<string>(StringComparer.Ordinal);

        for (var cur = t; cur != null && cur.FullName != "System.Object"; cur = cur.BaseType)
        {
            const BindingFlags f = BindingFlags.Public | BindingFlags.Instance | BindingFlags.DeclaredOnly;
            foreach (var m in cur.GetMethods(f))
                allPublicMethods.Add(MethodMatchKey(m));
            foreach (var p in cur.GetProperties(f))
            {
                var key = $"{p.Name}`{p.GetIndexParameters().Length}:{FormatType(p.PropertyType)}";
                allPublicProps.TryGetValue(key, out var existing);
                allPublicProps[key] = (existing.HasGet || p.GetGetMethod() != null, existing.HasSet || p.GetSetMethod() != null);
            }
            foreach (var e in cur.GetEvents(f))
                allPublicEvents.Add($"{e.Name}:{FormatType(e.EventHandlerType!)}");
        }

        var typeKey = GetTypeKey(t);
        var emittedExplicit = new HashSet<string>(StringComparer.Ordinal);
        foreach (var iface in only is { } said ? [said.Interface] : GetDirectInterfaces(t))
        {
            if (only is null && !IsSaidOf(t, iface)) continue;
            var ifaceName = FormatType(iface);
            var normIface = RuntimeKernelIndex.NormalizeType(ifaceName);
            foreach (var p in iface.GetProperties(BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance | BindingFlags.DeclaredOnly).Where(p => Counts(p.GetMethod ?? p.SetMethod!) && (p.GetMethod ?? p.SetMethod!).IsAbstract))
            {
                var pKey = $"{p.Name}`{p.GetIndexParameters().Length}:{FormatType(p.PropertyType)}";
                bool needGet = p.GetGetMethod(true) != null;
                bool needSet = p.GetSetMethod(true) != null;
                if (p.GetIndexParameters().Length == 0 && IsLeft($"{typeKey}::EXPLICIT:P:{normIface}.{p.Name}"))
                {
                    var (read, write) = (needGet ? OnlyFor(t, p.GetGetMethod(true)!) : "", needSet ? OnlyFor(t, p.GetSetMethod(true)!) : "");
                    if (read is null || write is null) Guess(t, $"{iface.Name}.{p.Name}");
                    sb.AppendLine($"{indent}{TypeOf(p)} {ifaceName}.{Esc(p.Name)} {{ {(needGet ? $"get {read} " : "")}{(needSet ? $"set {write} " : "")}}}");
                    continue;
                }
                var own = needSet || p.GetIndexParameters().Length > 0 ? null : Binder?.Explicit(t, p);
                if (own == null && allPublicProps.TryGetValue(pKey, out var cov) && (!needGet || cov.HasGet) && (!needSet || cov.HasSet))
                    continue;
                var idx = p.GetIndexParameters();
                if (idx.Length == 0 && _kernel.ExplicitMembers.Contains($"{typeKey}::EXPLICIT:P:{normIface}.{p.Name}"))
                    continue;
                if (idx.Length > 0 && _kernel.ExplicitMembers.Contains($"{typeKey}::EXPLICIT:I:{normIface}.{idx.Length}"))
                    continue;
                var expKey = $"{ifaceName}.P.{pKey}";
                if (!emittedExplicit.Add(expKey)) continue;
                var pt = TypeOf(p);
                var answer = own == null && idx.Length == 0 ? Answering(t, p) : null;
                var (gets, sets) = answer is null ? (needGet ? own ?? OfPeer(t, p, p.PropertyType, []) ?? Shape(t, p.GetGetMethod(true)!) ?? OnlyFor(t, p.GetGetMethod(true)!) ?? Binder?.Viewed(t, p.GetGetMethod(true)!) ?? (Initialized(t, p) is { } made ? $"=> {made};" : null) : null, needSet ? Shape(t, p.GetSetMethod(true)!) ?? OnlyFor(t, p.GetSetMethod(true)!) ?? Binder?.Viewed(t, p.GetSetMethod(true)!) : null) : (null, null);
                if (answer is null && (needGet && gets is null || needSet && sets is null)) Guess(t, $"{iface.Name}.{p.Name}");
                var g = needGet ? $"get {gets ?? $"=> {(answer is null ? "default!" : Esc(p.Name))};"} " : "";
                var s = needSet ? answer?.GetSetMethod() != null && answer.PropertyType == p.PropertyType ? $"set => {Esc(p.Name)} = value; " : $"set {sets ?? "{ }"} " : "";
                if (idx.Length == 0)
                    sb.AppendLine($"{indent}{pt} {ifaceName}.{Esc(p.Name)} {{ {g}{s}}}");
                else
                    sb.AppendLine($"{indent}{pt} {ifaceName}.this[{FormatParameters(idx, includeDefaults: false)}] {{ {g}{s}}}");
            }
            foreach (var e in iface.GetEvents(BindingFlags.Public | BindingFlags.Instance | BindingFlags.DeclaredOnly))
            {
                var eKey = $"{e.Name}:{FormatType(e.EventHandlerType!)}";
                if (allPublicEvents.Contains(eKey)) continue;
                if (_kernel.ExplicitMembers.Contains($"{typeKey}::EXPLICIT:E:{normIface}.{e.Name}")) continue;
                var expKey = $"{ifaceName}.E.{eKey}";
                if (!emittedExplicit.Add(expKey)) continue;
                if (e.EventHandlerType!.FullName == "System.EventHandler" && Binder?.Viewed(t, e) is { } raised)
                {
                    var held = $"_{char.ToLowerInvariant(iface.Name[1])}{iface.Name[2..]}{e.Name}";
                    sb.AppendLine($"{indent}private global::FerroUI.DotNet.Interop.FerroEvent {held};");
                    sb.AppendLine($"{indent}unsafe event {FormatType(e.EventHandlerType!)} {ifaceName}.{Esc(e.Name)} {{ add => global::FerroUI.DotNet.Interop.FerroEvent.Of(ref {held}, this, FerroHandle, &FerroAbi.{raised}).Raised += value; remove {{ if ({held} != null) {held}.Raised -= value; }} }}");
                    continue;
                }
                // One that nobody raises: who waits for it would wait for ever.
                Guess(t, $"{iface.Name}.{e.Name}");
                sb.AppendLine($"{indent}event {FormatType(e.EventHandlerType!)} {ifaceName}.{Esc(e.Name)} {{ add {{ }} remove {{ }} }}");
            }
            foreach (var m in iface.GetMethods(BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance | BindingFlags.DeclaredOnly).Where(Counts))
            {
                if (m.IsSpecialName) continue;
                if (!m.IsAbstract) continue;
                var mk = MethodMatchKey(m);
                var ga = m.IsGenericMethod ? m.GetGenericArguments().Length : 0;
                if (IsLeft($"{typeKey}::EXPLICIT:M:{normIface}.{m.Name}`{ga}({m.GetParameters().Length})"))
                {
                    if (OnlyFor(t, m) is not { } does) Guess(t, $"{iface.Name}.{Signature(m)}");
                    else sb.AppendLine($"{indent}{TypeOf(m.ReturnParameter)} {ifaceName}.{Esc(m.Name)}{FormatMethodGenericParams(m).Params}({FormatParameters(m.GetParameters(), includeDefaults: false)}) {does}");
                    continue;
                }
                if (allPublicMethods.Contains(mk)) continue;
                if (_kernel.ExplicitMembers.Contains($"{typeKey}::EXPLICIT:M:{normIface}.{m.Name}`{ga}({m.GetParameters().Length})"))
                    continue;
                var expKey = $"{ifaceName}.M.{mk}";
                if (!emittedExplicit.Add(expKey)) continue;
                var (gp, _) = FormatMethodGenericParams(m);
                _isOverride = true;
                sb.AppendLine($"{indent}{TypeOf(m.ReturnParameter)} {ifaceName}.{Esc(m.Name)}{gp}({FormatParameters(m.GetParameters(), includeDefaults: false)}) {Binder?.Net(t, m, $"{(m.DeclaringType!.IsGenericType ? m.DeclaringType.GetGenericTypeDefinition() : m.DeclaringType).FullName}.{m.Name}") ?? Binder?.Explicit(t, m) ?? Shown(t, m) ?? Forward(t, m)}");
                _isOverride = false;
            }
        }
    }

    private string Forward(Type owner, MethodInfo asked)
        => Answering(owner, asked) is null ? Served(owner, asked) ?? OfPeer(owner, asked, asked.ReturnType, asked.GetParameters()) ?? (IsAsked(owner) ? Binder?.Method(owner, asked) : null) ?? (IsEnumerated(owner, asked) ? "=> GetEnumerator();" : Shape(owner, asked) ?? OnlyFor(owner, asked) ?? Binder?.Viewed(owner, asked) ?? Unanswered(owner, asked))
            : $"=> {Esc(asked.Name)}({string.Join(", ", asked.GetParameters().Select(p => (p.IsOut ? "out " : p.ParameterType.IsByRef ? "ref " : "") + Esc(p.Name!)))});";

    private string Unanswered(Type owner, MethodInfo asked)
    {
        Guess(owner, $"{asked.DeclaringType!.Name}.{Signature(asked)}");
        return FormatDefaultBody(asked);
    }

    /// <summary>Whether what an interface asks for is the enumerator a type has in a form of its own.</summary>
    private static bool IsEnumerated(Type owner, MethodInfo asked)
        => asked.Name == "GetEnumerator" && asked.GetParameters().Length == 0
           && owner.GetMethod("GetEnumerator", BindingFlags.Public | BindingFlags.Instance, []) is { } has && has.ReturnType.GetInterfaces().Any(i => i.Name == asked.ReturnType.Name);

    private string MethodMatchKey(MethodInfo m)
    {
        var ga = m.IsGenericMethod ? m.GetGenericArguments().Length : 0;
        var ps = string.Join(",", m.GetParameters().Select(p => FormatType(p.ParameterType)));
        return $"{FormatType(m.ReturnType)} {m.Name}`{ga}({ps})";
    }

    private static string FormatDefaultBody(MethodInfo m)
    {
        var outAssigns = new List<string>();
        foreach (var p in m.GetParameters())
        {
            if (p.IsOut && p.ParameterType.IsByRef)
                outAssigns.Add($"{Esc(p.Name ?? "arg")} = default!;");
        }
        var prefix = outAssigns.Count > 0 ? string.Join(" ", outAssigns) + " " : "";
        if (m.ReturnType.FullName == "System.Void")
            return $"{{ {prefix}}}";
        return $"{{ {prefix}return default!; }}";
    }

    private void AppendInheritanceModifiers(List<string> mods, Type owner, MethodInfo m)
    {
        if (!m.IsVirtual) return;
        bool isNewSlot = (m.Attributes & MethodAttributes.VtableLayoutMask) == MethodAttributes.NewSlot;
        if (isNewSlot)
        {
            if (m.IsFinal) return; // Non-virtual interface implementation
            if (m.IsAbstract && owner.IsAbstract) mods.Add("abstract");
            else if (!owner.IsSealed) mods.Add("virtual");
        }
        else
        {
            if (FindVirtualBaseSlot(owner, m) == null)
            {
                if (!m.IsFinal && !owner.IsSealed) mods.Add("virtual");
                return;
            }
            if (m.IsFinal) { mods.Add("sealed"); mods.Add("override"); }
            else if (m.IsAbstract && owner.IsAbstract) { mods.Add("abstract"); mods.Add("override"); }
            else mods.Add("override");
        }
    }

    private bool IsReuseSlotOverride(Type owner, MethodInfo m) =>
        m.IsVirtual && (m.Attributes & MethodAttributes.VtableLayoutMask) == MethodAttributes.ReuseSlot && FindVirtualBaseSlot(owner, m) != null;

    private MethodInfo? FindVirtualBaseSlot(Type owner, MethodInfo m)
    {
        var arity = m.IsGenericMethod ? m.GetGenericArguments().Length : 0;
        var pCount = m.GetParameters().Length;
        for (var b = owner.BaseType; b != null; b = b.BaseType)
        {
            foreach (var bm in b.GetMethods(BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance | BindingFlags.DeclaredOnly))
            {
                if (bm.Name != m.Name) continue;
                if (!bm.IsVirtual || bm.IsFinal) continue;
                if (!IsMemberVisible(bm)) continue;
                if ((bm.IsGenericMethod ? bm.GetGenericArguments().Length : 0) != arity) continue;
                if (bm.GetParameters().Length != pCount) continue;
                return bm;
            }
        }
        return null;
    }

    private MethodInfo? FindExactVirtualBaseSlot(Type owner, MethodInfo m)
    {
        var arity = m.IsGenericMethod ? m.GetGenericArguments().Length : 0;
        var mps = m.GetParameters().Select(p => FormatType(p.ParameterType)).ToArray();
        for (var b = owner.BaseType; b != null; b = b.BaseType)
        {
            foreach (var bm in b.GetMethods(BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance | BindingFlags.DeclaredOnly))
            {
                if (bm.Name != m.Name) continue;
                if (!bm.IsVirtual || bm.IsFinal) continue;
                if (!IsMemberVisible(bm)) continue;
                if ((bm.IsGenericMethod ? bm.GetGenericArguments().Length : 0) != arity) continue;
                var bps = bm.GetParameters();
                if (bps.Length != mps.Length) continue;
                bool same = true;
                for (int i = 0; i < mps.Length; i++)
                {
                    if (FormatType(bps[i].ParameterType) != mps[i]) { same = false; break; }
                }
                if (same) return bm;
            }
        }
        return null;
    }

    private (string Params, string Constraints) FormatOwnGenericParams(Type t, bool allowVariance)
    {
        if (!t.IsGenericType) return ("", "");
        int parentCount = t.DeclaringType?.IsGenericType == true ? t.DeclaringType.GetGenericArguments().Length : 0;
        var own = t.GetGenericArguments().Skip(parentCount).ToArray();
        if (own.Length == 0) return ("", "");
        return FormatGenericParamList(own, allowVariance);
    }

    private (string Params, string Constraints) FormatMethodGenericParams(MethodInfo m)
    {
        if (!m.IsGenericMethod) return ("", "");
        return FormatGenericParamList(m.GetGenericArguments(), allowVariance: false);
    }

    private (string Params, string Constraints) FormatGenericParamList(Type[] args, bool allowVariance)
    {
        var names = new List<string>();
        var constraints = new StringBuilder();
        foreach (var gp in args)
        {
            var v = "";
            if (allowVariance)
            {
                var va = gp.GenericParameterAttributes & GenericParameterAttributes.VarianceMask;
                if (va == GenericParameterAttributes.Covariant) v = "out ";
                else if (va == GenericParameterAttributes.Contravariant) v = "in ";
            }
            names.Add(string.Concat(SafeCustomAttributes(gp).Where(static ca => AttributeCheck.IsWritten(ca.AttributeType.FullName!)).Select(ca => FormatAttribute(ca) + " ")) + v + Esc(gp.Name));

            var cl = new List<string>();
            var annotation = NullablesOf(SafeCustomAttributes(gp), (MemberInfo?)gp.DeclaringMethod ?? gp.DeclaringType).Next();
            var spa = gp.GenericParameterAttributes & GenericParameterAttributes.SpecialConstraintMask;
            bool isStruct = (spa & GenericParameterAttributes.NotNullableValueTypeConstraint) != 0;
            bool isUnmanaged = isStruct && HasAttr(gp, "System.Runtime.CompilerServices.IsUnmanagedAttribute");
            if (isUnmanaged) cl.Add("unmanaged");
            else if (isStruct) cl.Add("struct");
            else if ((spa & GenericParameterAttributes.ReferenceTypeConstraint) != 0) cl.Add(annotation == 2 ? "class?" : "class");
            else if (annotation == 1 && gp.GetGenericParameterConstraints().Length == 0) cl.Add("notnull");

            var constrained = gp.GetGenericParameterConstraints();
            var annotations = constrained.Length == 0 ? [] : _plain.AnnotationsOfConstraints(gp);
            foreach (var (c, own) in constrained.Zip(annotations))
            {
                if (c.FullName == "System.ValueType" && isStruct) continue;
                cl.Add(FormatType(c) + ((own ?? NullablesOf([], (MemberInfo?)gp.DeclaringMethod ?? gp.DeclaringType).Next()) == 2 ? "?" : ""));
            }
            if ((spa & GenericParameterAttributes.DefaultConstructorConstraint) != 0 && !isStruct)
                cl.Add("new()");

            if (cl.Count > 0)
                constraints.Append($" where {Esc(gp.Name)} : {string.Join(", ", cl)}");
        }
        return ($"<{string.Join(", ", names)}>", constraints.ToString());
    }

    private string FormatParameters(ParameterInfo[] parameters, bool includeDefaults = true)
    {
        var parts = new List<string>(parameters.Length);
        for (int i = 0; i < parameters.Length; i++)
        {
            var p = parameters[i];
            var pMods = new List<string>();
            if (HasAttr(p, "System.ParamArrayAttribute")) pMods.Add("params");
            if (p.ParameterType.IsByRef)
            {
                if (p.IsOut && !p.IsIn) pMods.Add("out");
                else if (p.IsIn && HasAttr(p, "System.Runtime.CompilerServices.IsReadOnlyAttribute")) pMods.Add("in");
                else pMods.Add("ref");
            }
            var pt = p.ParameterType.IsByRef ? p.ParameterType.GetElementType()! : p.ParameterType;
            var pName = Esc(string.IsNullOrEmpty(p.Name) ? $"arg{i}" : p.Name);
            var defVal = "";
            if (includeDefaults && p.HasDefaultValue && !p.ParameterType.IsByRef)
            {
                defVal = " = " + FormatDefaultParam(p.RawDefaultValue, pt);
            }
            var carried = string.Concat(SafeCustomAttributes(p).Where(IsSaid).Select(ca => FormatAttribute(ca) + " "));
            var prefix = carried + (pMods.Count > 0 ? string.Join(" ", pMods) + " " : "");
            parts.Add($"{prefix}{TypeOf(p)} {pName}{defVal}");
        }
        return string.Join(", ", parts);
    }

    private string FormatDefaultParam(object? val, Type targetType)
    {
        if (val is null || val is DBNull)
        {
            return (targetType.IsValueType || targetType.IsGenericParameter) ? "default" : "null";
        }
        if (targetType.IsEnum)
            return $"({FormatType(targetType)}){FormatLiteral(val, targetType.GetEnumUnderlyingType())}";
        if (targetType.IsGenericType && targetType.GetGenericTypeDefinition().FullName == "System.Nullable`1")
        {
            var inner = targetType.GetGenericArguments()[0];
            return inner.IsEnum
                ? $"({FormatType(inner)}){FormatLiteral(val, inner.GetEnumUnderlyingType())}"
                : FormatLiteral(val, inner);
        }
        return FormatLiteral(val, targetType);
    }

    private string FormatLiteral(object? val, Type targetType)
    {
        if (val is null) return "null";
        return val switch
        {
            bool b => b ? "true" : "false",
            char c => $"'\\u{(int)c:X4}'",
            string s => "\"" + s.Replace("\\", "\\\\").Replace("\"", "\\\"").Replace("\r", "\\r").Replace("\n", "\\n").Replace("\0", "\\0") + "\"",
            float f when float.IsNaN(f) => "float.NaN",
            float f when float.IsPositiveInfinity(f) => "float.PositiveInfinity",
            float f when float.IsNegativeInfinity(f) => "float.NegativeInfinity",
            float f => f.ToString("R", CultureInfo.InvariantCulture) + "f",
            double d when double.IsNaN(d) => "double.NaN",
            double d when double.IsPositiveInfinity(d) => "double.PositiveInfinity",
            double d when double.IsNegativeInfinity(d) => "double.NegativeInfinity",
            double d => d.ToString("R", CultureInfo.InvariantCulture) + "d",
            decimal dec => dec.ToString(CultureInfo.InvariantCulture) + "m",
            sbyte sb => sb.ToString(CultureInfo.InvariantCulture),
            byte b => b.ToString(CultureInfo.InvariantCulture),
            short s => s.ToString(CultureInfo.InvariantCulture),
            ushort us => us.ToString(CultureInfo.InvariantCulture),
            int i => i == int.MinValue ? "int.MinValue" : i.ToString(CultureInfo.InvariantCulture),
            uint ui => ui.ToString(CultureInfo.InvariantCulture) + "u",
            long l => l == long.MinValue ? "long.MinValue" : l.ToString(CultureInfo.InvariantCulture) + "L",
            ulong ul => ul.ToString(CultureInfo.InvariantCulture) + "UL",
            _ => $"default({FormatType(targetType)})",
        };
    }

    private string FormatAttrArg(CustomAttributeTypedArgument arg)
    {
        if (arg.Value is Type tv) return $"typeof({FormatType(tv)})";
        if (arg.ArgumentType.IsArray && arg.Value is System.Collections.Generic.IReadOnlyCollection<CustomAttributeTypedArgument> items)
        {
            var elem = FormatType(arg.ArgumentType.GetElementType()!);
            return $"new {elem}[] {{ {string.Join(", ", items.Select(FormatAttrArg))} }}";
        }
        if (arg.ArgumentType.IsEnum)
            return FormatLiteral(arg.Value, arg.ArgumentType.GetEnumUnderlyingType()) is var number && $"({FormatType(arg.ArgumentType)})" is var to && number.StartsWith('-') ? $"{to}({number})" : to + number;
        return FormatLiteral(arg.Value, arg.ArgumentType);
    }

    private void EmitTypeAttributes(StringBuilder sb, Type t, string indent, bool isEnum)
    {
        foreach (var ca in SafeCustomAttributes(t).Where(ca => ca.AttributeType.Name != "ObsoleteAttribute" || IsSaid(ca)))
        {
            var fn = ca.AttributeType.FullName;
            if (isEnum && fn == "System.FlagsAttribute")
                sb.AppendLine($"{indent}[global::System.Flags]");
            else if (fn == "System.AttributeUsageAttribute" || fn != "System.Reflection.DefaultMemberAttribute" && AttributeCheck.IsWritten(fn!) && !_kernel.Attributes.Contains($"{GetTypeKey(t)}:{ca.AttributeType.Name.Replace("Attribute", "")}") && !NamesHidden(t, ca))
                sb.AppendLine(indent + FormatAttribute(ca));
        }
    }

    /// <summary>Whether a debugger is told to show a member that is not there: what only the original has inside.</summary>
    private static bool NamesHidden(Type t, CustomAttributeData ca)
        => ca.AttributeType.Name == "DebuggerDisplayAttribute" && ca.ConstructorArguments is [{ Value: string text }]
            && text.Split('{').Skip(1).Select(static part => new string([.. part.TakeWhile(static c => char.IsLetterOrDigit(c) || c == '_')])).Any(name => name.Length > 0 && t.GetMember(name).Length == 0);

    private string FormatAttribute(CustomAttributeData ca)
    {
        var named = ca.NamedArguments.Select(n => $"{n.MemberName} = {FormatAttrArg(n.TypedValue)}");
        return $"[global::{ca.AttributeType.FullName}({string.Join(", ", ca.ConstructorArguments.Select(FormatAttrArg).Concat(named))})]";
    }

    /// <summary>A tuple with the names of its elements, as `(Stream stream, Assembly assembly)`.</summary>
    private static string WithNames(string type, IList<CustomAttributeData> attributes)
    {
        const string tuple = "global::System.ValueTuple<";
        if (!type.StartsWith(tuple, StringComparison.Ordinal)
            || attributes.FirstOrDefault(a => a.AttributeType.Name == "TupleElementNamesAttribute") is not { } named
            || named.ConstructorArguments[0].Value is not IReadOnlyCollection<CustomAttributeTypedArgument> names) return type;
        var elements = new List<string>();
        int depth = 0, start = tuple.Length;
        for (int i = start; i < type.Length; i++)
        {
            if (type[i] == '<') depth++;
            else if (depth > 0) depth -= type[i] == '>' ? 1 : 0;
            else if (type[i] is ',' or '>') { elements.Add(type[start..i].Trim()); start = i + 1; }
        }
        return elements.Count != names.Count ? type : $"({string.Join(", ", elements.Zip(names, (element, name) => name.Value is string known ? $"{element} {known}" : element))})";
    }

    public string FormatType(Type t) => FormatType(t, null);

    private string FormatType(Type t, Nullables? nullables)
    {
        if (t.IsByRef) return FormatType(t.GetElementType()!, nullables);
        if (t.IsPointer) return FormatType(t.GetElementType()!, nullables) + "*";
        if (t.IsFunctionPointer)
            return $"delegate* {(t.IsUnmanagedFunctionPointer ? "unmanaged" : "managed")}<{string.Join(", ", t.GetFunctionPointerParameterTypes().Append(t.GetFunctionPointerReturnType()).Select(one => FormatType(one, nullables)))}>";
        bool isStruct = t.IsValueType || t.IsGenericParameter;
        var mark = t.IsGenericParameter ? nullables?.Mark() is "?" && !(_isOverride && t.DeclaringMethod != null) ? "?" : "" : !isStruct ? nullables?.Mark() ?? "" : "";
        if (isStruct && t.IsGenericType && t.FullName?.StartsWith("System.Nullable`1", StringComparison.Ordinal) != true) nullables?.Next();
        if (t.IsArray)
        {
            var elem = FormatType(t.GetElementType()!, nullables);
            int rank = t.GetArrayRank();
            return (rank == 1 ? elem + "[]" : $"{elem}[{new string(',', rank - 1)}]") + mark;
        }
        if (t.IsGenericParameter) return Esc(t.Name) + mark;

        switch (t.FullName)
        {
            case "System.Void": return "void";
            case "System.Object": return "object" + mark;
            case "System.String": return "string" + mark;
            case "System.Boolean": return "bool";
            case "System.Byte": return "byte";
            case "System.SByte": return "sbyte";
            case "System.Int16": return "short";
            case "System.UInt16": return "ushort";
            case "System.Int32": return "int";
            case "System.UInt32": return "uint";
            case "System.Int64": return "long";
            case "System.UInt64": return "ulong";
            case "System.Single": return "float";
            case "System.Double": return "double";
            case "System.Decimal": return "decimal";
            case "System.Char": return "char";
            case "System.IntPtr": return "nint";
            case "System.UIntPtr": return "nuint";
        }

        // Split nested type chain and distribute generic arguments accurately
        if (!IsPresent(t)) Guess(t, "there is no such type");
        var chain = new Stack<Type>();
        for (var cur = t; cur != null; cur = cur.DeclaringType)
            chain.Push(cur);

        var allGenArgs = t.IsGenericType ? t.GetGenericArguments() : Array.Empty<Type>();
        int argOffset = 0;
        var sb = new StringBuilder();
        bool first = true;
        while (chain.Count > 0)
        {
            var seg = chain.Pop();
            if (first)
            {
                sb.Append("global::");
                if (!string.IsNullOrEmpty(seg.Namespace))
                {
                    sb.Append(seg.Namespace);
                    sb.Append('.');
                }
                first = false;
            }
            else
            {
                sb.Append('.');
            }

            int segArity = GetOwnArity(seg);
            sb.Append(Esc(StripArity(seg.Name)));
            if (segArity > 0)
            {
                sb.Append('<');
                for (int i = 0; i < segArity; i++)
                {
                    if (i > 0) sb.Append(", ");
                    if (argOffset + i < allGenArgs.Length)
                        sb.Append(FormatType(allGenArgs[argOffset + i], nullables));
                    else
                        sb.Append("object");
                }
                sb.Append('>');
                argOffset += segArity;
            }
        }
        return sb.Append(mark).ToString();
    }

    private static int GetOwnArity(Type t)
    {
        var idx = t.Name.IndexOf('`');
        return idx >= 0 && int.TryParse(t.Name[(idx + 1)..], out int n) ? n : 0;
    }

    private static string StripArity(string name)
    {
        var idx = name.IndexOf('`');
        return idx >= 0 ? name[..idx] : name;
    }

    private static IEnumerable<Type> GetDirectInterfaces(Type t)
    {
        var all = t.GetInterfaces();
        if (all.Length == 0) return Array.Empty<Type>();
        var inherited = new HashSet<string>(StringComparer.Ordinal);
        if (t.BaseType != null)
        {
            foreach (var bi in t.BaseType.GetInterfaces())
                inherited.Add(bi.FullName ?? bi.Name);
        }
        return all.Where(i => !inherited.Contains(i.FullName ?? i.Name));
    }

    private static bool IsFrameworkPropertyField(Type t)
    {
        var n = t.IsGenericType ? StripArity(t.GetGenericTypeDefinition().Name) : t.Name;
        return n is "StyledProperty" or "DirectProperty" or "AttachedProperty" || n == ProjectionProfile.Current.Source.TypePrefix + "Property";
    }

    private static bool IsCompatibleFrameworkProperty(Type propFieldType, Type clrPropType)
    {
        if (!propFieldType.IsGenericType) return false;
        var args = propFieldType.GetGenericArguments();
        var valType = args[^1];
        return valType.FullName == clrPropType.FullName;
    }

    private static bool IsRoutedEventField(Type t)
    {
        var n = t.IsGenericType ? StripArity(t.GetGenericTypeDefinition().Name) : t.Name;
        return n is "RoutedEvent";
    }

    private static bool DerivesFrom(Type t, string fullName)
    {
        for (var cur = t; cur != null; cur = cur.BaseType)
            if (cur.FullName == fullName) return true;
        return false;
    }

    private static bool IsDelegate(Type t) =>
        t.BaseType?.FullName is "System.MulticastDelegate" or "System.Delegate";

    /// <summary>What applications see, and the internal declarations linked source needs (<c>internals</c> of the table).</summary>
    private bool IsVisible(Type t)
    {
        if (t.IsPublic || _table.Internals.Contains(t.FullName ?? "")) return true;
        if (t.IsNestedPublic || t.IsNestedFamily || t.IsNestedFamORAssem)
            return t.DeclaringType != null && IsVisible(t.DeclaringType);
        return false;
    }

    /// <summary>What applications see, and the internal members linked source needs (<c>internals</c> of the table).</summary>
    private bool IsMemberVisible(MethodBase m) => m.IsPublic && IsUsed(m) || m.IsFamily || m.IsFamilyOrAssembly || m is ConstructorInfo && IsAwaited(m.DeclaringType!) || m is ConstructorInfo { IsPrivate: true } made && (IsNumber(made) || PropertyFacts.IsMaker(made)) || IsInternal(m) && Named.Contains(NameOf(m)) && IsAnswered(m) || (IsInternal(m) || m.IsPrivate) && $"{m.DeclaringType!.FullName}." is var of && (_table.Internals.Contains(of + m.Name) || m is ConstructorInfo && _table.Internals.Contains(of + Signature(m))) || (m.IsPrivate || IsInternal(m) || IsPrivate(m.DeclaringType!)) && IsLeft(m);
    private bool IsMemberVisible(FieldInfo f) => f.IsPublic && (!f.IsStatic || !IsInternal(f.DeclaringType!) || f.DeclaringType!.IsEnum || Named.Contains(f.Name)) || f.IsFamily || f.IsFamilyOrAssembly || f.IsAssembly && Named.Contains(f.Name) || IsNamed(f) || !f.IsPublic && IsLeft(f);

    /// <summary>Whether the table names a field that is not public: the class keeps something there that members written here read, and it is internal then.</summary>
    private bool IsNamed(FieldInfo f) => (f.IsPrivate || f.IsAssembly) && _table.Internals.Contains($"{(f.DeclaringType!.IsConstructedGenericType ? f.DeclaringType.GetGenericTypeDefinition() : f.DeclaringType).FullName}.{f.Name}");

    /// <summary>Whether a public member of an internal type is there: somebody names it, or a class above it or an interface asks for it.</summary>
    private bool IsUsed(MethodBase m) => !IsInternal(m.DeclaringType!) || m.IsVirtual || m.IsConstructor || m.IsSpecialName && !m.IsStatic || m.Name.StartsWith("op_", StringComparison.Ordinal) || m.Name.StartsWith('<') || Named.Contains(NameOf(m)) || IsRecord(m.DeclaringType!);

    private static string GetTypeVisibility(Type t)
    {
        if (t.IsPublic || t.IsNestedPublic) return "public";
        if (t.IsNestedFamORAssem) return "protected internal";
        if (t.IsNestedFamily) return "protected";
        return "internal";
    }

    /// <summary>The bodies bind.json gives members that are of .NET alone.</summary>
    internal IReadOnlyDictionary<string, string> BodiesOfNet => _table.Net;

    private static string GetMethodVisibility(MethodBase m)
    {
        if (m.IsPublic) return "public";
        // What overrides a member of another assembly that does not know this one as a friend says "protected" alone, though its metadata says both.
        if (m.IsFamilyOrAssembly) return "protected internal";
        if (m.IsFamily) return "protected";
        return m.IsFamilyAndAssembly ? "private protected" : m.IsPrivate ? "private" : "internal";
    }

    private static string GetFieldVisibility(FieldInfo f)
    {
        if (f.IsPublic) return "public";
        if (f.IsFamilyOrAssembly) return "protected internal";
        if (f.IsFamily) return "protected";
        return f.IsPrivate ? "private" : "internal";
    }

    private static string MoreAccessible(MethodInfo? a, MethodInfo? b)
    {
        if ((a != null && a.IsPublic) || (b != null && b.IsPublic)) return "public";
        if ((a != null && a.IsFamilyOrAssembly) || (b != null && b.IsFamilyOrAssembly)) return "protected internal";
        if (a?.IsFamily == true || b?.IsFamily == true) return "protected";
        return a?.IsAssembly == true || b?.IsAssembly == true ? "internal" : a?.IsPrivate != false && b?.IsPrivate != false ? "private" : "private protected";
    }

    private static string AccessorPrefix(MethodInfo m, string propVis)
    {
        var v = GetMethodVisibility(m);
        return v == propVis ? "" : v + " ";
    }

    private static bool IsInitOnlySetter(MethodInfo setter)
    {
        try
        {
            return setter.ReturnParameter.GetRequiredCustomModifiers()
                .Any(m => m.FullName == "System.Runtime.CompilerServices.IsExternalInit");
        }
        catch { return false; }
    }

    private bool NeedsUnsafe(Type t)
    {
        const BindingFlags f = BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance | BindingFlags.Static | BindingFlags.DeclaredOnly;
        foreach (var field in t.GetFields(f))
            if (IsMemberVisible(field) && IsPointerType(field.FieldType)) return true;
        foreach (var m in t.GetMethods(f))
        {
            if (!IsMemberVisible(m)) continue;
            if (IsPointerType(m.ReturnType)) return true;
            if (m.GetParameters().Any(p => IsPointerType(p.ParameterType))) return true;
        }
        foreach (var c in t.GetConstructors(f))
            if (IsMemberVisible(c) && c.GetParameters().Any(p => IsPointerType(p.ParameterType))) return true;
        foreach (var p in t.GetProperties(f))
        {
            var g = p.GetGetMethod(true);
            var s = p.GetSetMethod(true);
            if (((g != null && IsMemberVisible(g)) || (s != null && IsMemberVisible(s))) && IsPointerType(p.PropertyType))
                return true;
        }
        return false;
    }

    private static bool IsPointerType(Type t)
    {
        if (t.IsPointer || t.IsFunctionPointer) return true;
        if (t.IsByRef || t.IsArray) return IsPointerType(t.GetElementType()!);
        if (t.IsGenericType) return t.GetGenericArguments().Any(IsPointerType);
        return false;
    }

    private static bool IsCompilerGenerated(MemberInfo m) =>
        m.Name.Contains('<') || m.Name.Contains('$') || HasAttr(m, "System.Runtime.CompilerServices.CompilerGeneratedAttribute");

    private static bool HasAttr(MemberInfo m, string attrFullName) =>
        SafeCustomAttributes(m).Any(a => a.AttributeType.FullName == attrFullName);

    private static bool HasAttr(ParameterInfo p, string attrFullName)
    {
        try { return p.CustomAttributes.Any(a => a.AttributeType.FullName == attrFullName); }
        catch { return false; }
    }

    private static IList<CustomAttributeData> SafeCustomAttributes(MemberInfo m)
    {
        try { return m.CustomAttributes.ToList(); }
        catch { return Array.Empty<CustomAttributeData>(); }
    }

    private static IList<CustomAttributeData> SafeCustomAttributes(ParameterInfo p)
    {
        try { return p.CustomAttributes.ToList(); }
        catch { return Array.Empty<CustomAttributeData>(); }
    }

    private static IList<CustomAttributeData> SafeCustomAttributes(Assembly a)
    {
        try { return a.CustomAttributes.ToList(); }
        catch { return Array.Empty<CustomAttributeData>(); }
    }

    private static string GetTypeKey(Type t)
    {
        if (t.IsNested && t.DeclaringType != null)
            return GetTypeKey(t.DeclaringType) + "+" + t.Name;
        return string.IsNullOrEmpty(t.Namespace) ? t.Name : $"{t.Namespace}.{t.Name}";
    }

    private static string Esc(string name) => Keywords.Contains(name) ? "@" + name : name;
}
