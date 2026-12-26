using System;
using System.Collections.Generic;
using System.Linq;
using System.Reflection;
using System.Text;

namespace FerroUI.Avalonia.Generator;

/// <summary>How a type of the public API stands for one of FerroUI.</summary>
internal enum Form
{
    /// <summary>FerroUI has no such type, or none the binder has a form for.</summary>
    None,
    /// <summary>A struct with the C layout: it is passed as it lies in memory.</summary>
    Value,
    /// <summary>An object of the object model: the instance of .NET has the handle (<c>AvaloniaObject</c>).</summary>
    Element,
    /// <summary>Another object of FerroUI: the instance of .NET owns a handle.</summary>
    Owned,
    /// <summary>An interface: an object of FerroUI or of .NET.</summary>
    Interface,
    /// <summary>A small struct that .NET has as a class: the instance has the struct in it.</summary>
    Inline,
    Enum,
}

/// <summary>Writes the bodies of the public API as calls of the C ABI. A member is bound when FerroUI has one of its name whose
/// parameters all have a form; the C declaration decides what is passed.</summary>
internal sealed partial class AbiBinder(AbiModel model, Func<Type, string> format, BindTable table)
{
    private readonly Dictionary<Type, (Form Form, AbiType? Type)> _forms = [];
    /// <summary>The members of bound types that have no call, and why.</summary>
    public List<string> Unbound { get; } = [];

    public SortedSet<string> Used { get; } = new(StringComparer.Ordinal);
    /// <summary>The types that lie in memory as a struct of C does, of every assembly so far.</summary>
    private static readonly Dictionary<string, Type> _structs = new(StringComparer.Ordinal);
    public string Why { get; private set; } = "";

    /// <summary>The classes of <c>made_by_net</c>.</summary>
    public IReadOnlySet<string> MadeByNet => table.MadeByNet;
    /// <summary>The properties of <c>written</c>, by their class.</summary>
    public IReadOnlyDictionary<string, string> Written => table.Written;

    /// <summary>Types whose name in FerroUI is another one.</summary>
    private static readonly Dictionary<string, string> Renamed = new(StringComparer.Ordinal)
    {
        ["Avalonia.AvaloniaObject"] = "FerroObject", ["Avalonia.AvaloniaProperty"] = "FerroProperty", ["Avalonia.Collections.AvaloniaList`1"] = "FerroList", ["Avalonia.Headless.AvaloniaHeadlessPlatform"] = "FerroHeadlessPlatform", ["Avalonia.Headless.AvaloniaHeadlessPlatformOptions"] = "FerroHeadlessPlatformOptions",
        ["Avalonia.Markup.Xaml.XamlIl.Runtime.IAvaloniaXamlIlParentStackProvider"] = "IFerroXamlIlParentStackProvider", ["Avalonia.Browser.AvaloniaView"] = "FerroView", ["Avalonia.Dialogs.Internal.AvaloniaDialogsInternalViewModelBase"] = "FerroDialogsInternalViewModelBase",
    };

    public (Form Form, AbiType? Type) FormOf(Type t)
    {
        if (_forms.TryGetValue(t, out var known)) return known;
        _forms[t] = (Form.None, null);
        return _forms[t] = Find(t);
    }

    private (Form, AbiType?) Find(Type t)
    {
        if (t.Namespace?.StartsWith("Avalonia", StringComparison.Ordinal) != true || t.IsGenericParameter) return (Form.None, null);
        var name = Renamed.GetValueOrDefault(t.IsConstructedGenericType ? t.GetGenericTypeDefinition().FullName! : t.FullName ?? t.Name) ?? t.Name.Split('`')[0];
        // A type inside another has the name of both: Matrix.Decomposed is MatrixDecomposed.
        if (t.IsNested && model.TypesByName.ContainsKey(t.DeclaringType!.Name + name)) name = t.DeclaringType.Name + name;
        if (!model.TypesByName.TryGetValue(name, out var all)) return (Form.None, null);
        string space = string.Join("::", (t.Namespace ?? "").Split('.').Skip(1).Select(AbiModel.Snake));
        bool element = IsElement(t);
        var type = all.OrderByDescending(a => element && (a.Kind == "class" || a.Name == "FerroObject")).ThenByDescending(a => a.Path.Contains("::" + space + "::", StringComparison.Ordinal) && space.Length > 0).ThenBy(a => a.Path.Length).First();
        if (t.IsEnum) return type.Variants.Length > 0 ? (Form.Enum, type) : (Form.None, type);
        // A class of functions only.
        if (IsStatic(t) && table.Owned.Contains(t.FullName ?? "")) return (Form.Owned, type);
        if (t.IsInterface) return type.Kind == "trait" ? (Form.Interface, type) : (Form.None, type);
        if (type.Struct != null) return t.IsValueType ? (Form.Value, type) : (Form.None, type);
        if (type.ValueStruct != null && t.IsValueType) return (Form.Value, type with { Struct = type.ValueStruct });
        if (type.ValueStruct != null && table.Inline.Contains(t.FullName!)) return (Form.Inline, type with { Struct = type.ValueStruct });
        if (IsPeer(t)) return type.Kind == "class" ? (Form.Element, type) : (Form.None, type);
        if (element) return type.Kind == "class" || type.Name == "FerroObject" ? (Form.Element, type) : (Form.None, type);
        if (type.Kind == "class") return (Form.Owned, type);
        // One the C ABI has no handle for has functions of the library of this package.
        return type.Kind is "struct" or "trait" && type.Handle != null || type.Kind == "enum" || type.Kind == "struct" && table.Owned.Contains(t.FullName ?? "") ? (Form.Owned, type) : (Form.None, type);
    }

    /// <summary>Whether a class is an automation peer: each has its object in FerroUI.</summary>
    public static bool IsPeer(Type t)
    {
        for (var b = t; b != null; b = b.BaseType) if (b.FullName == "Avalonia.Automation.Peers.AutomationPeer") return true;
        return false;
    }

    /// <summary>The function that makes a peer of a class for a control. A class that is only a base has none.</summary>
    public string? MakesPeer(Type t)
    {
        var made = FormOf(t).Type is { } type ? model.Members.GetValueOrDefault(type.Path)?.Find(static item => item is { Name: "new", Receiver: null, Function: not null, Parameters.Length: 1 }) : null;
        if (made != null) Used.Add(made.Function!);
        return made?.Function;
    }

    public static bool IsStatic(Type t) => t is { IsAbstract: true, IsSealed: true };

    private static bool IsElement(Type t)
    {
        for (var b = t; b != null; b = b.BaseType) if (b.FullName == "Avalonia.AvaloniaObject") return true;
        return false;
    }

    // ---- Members -----------------------------------------------------------------------------------------------------------

    /// <summary>The type of FerroUI whose members are looked at for a class, and the handle of its object.</summary>
    private (AbiType Type, string Handle)? _view;

    private string? InViews(Type owner, Func<string?> bind)
    {
        foreach (var view in table.Views[owner.FullName!].Split('|'))
        {
            var (name, handle) = (view[..view.IndexOf(':')], view[(view.IndexOf(':') + 1)..]);
            _view = (model.TypesByName[name].OrderBy(static t => t.Path.Length).First(), handle);
            try { if (bind() is { } body) return body; }
            finally { _view = null; }
        }
        return null;
    }

    /// <summary>Whether the member that is bound is one of an interface FerroUI has the object of.</summary>
    private bool _isPromised;

    /// <summary>Binds a member of an interface FerroUI has the objects of: that interface or one it extends has the function.</summary>
    public string? Promised(Type of, Func<Type, string?> bind)
    {
        foreach (var one in of.GetInterfaces().Prepend(of))
        {
            if (FormOf(one).Type is not { } type) continue;
            (_view, _isPromised) = ((type, "FerroHandle"), true);
            try { if (bind(one) is { } body) return body; }
            finally { (_view, _isPromised) = (null, false); }
        }
        return null;
    }

    /// <summary>The property whose getter is written, where it can be set to a new object of its type.</summary>
    private string? _settable;

    public string? Getter(Type owner, PropertyInfo p)
    {
        if (_view is null && table.Views.ContainsKey(owner.FullName ?? "")) return InViews(owner, () => Getter(owner, p));
        _settable = p.SetMethod != null && p.PropertyType.GetConstructor([]) != null ? p.Name : null;
        var snake = AbiModel.Snake(p.Name);
        if (table.Net.TryGetValue(KeyOf(owner, p.Name, []), out var net)) return net;
        var (form, type) = FormOf(owner);
        if (form is Form.Value or Form.Inline && p.GetIndexParameters().Length == 0 && !p.GetMethod!.IsStatic && Field(owner, snake) is { } held) return held.Type == format(p.PropertyType) ? $"=> {held.Name};" : $"=> ({format(p.PropertyType)}){held.Name};";
        if (p.GetIndexParameters() is { Length: > 0 } index) return Keyed(owner, p.GetMethod!) ?? (ItemsOf(owner) != null ? $"=> Items[{Escape(index[0].Name!)}];" : AtIndex(owner, Bind(owner, [table.Members.GetValueOrDefault(KeyOf(owner, p.Name, index)) ?? "get", "item"], false, index.Select(static i => (i.Name!, i.ParameterType, false)).ToArray(), p.PropertyType, []), index));
        // A value of .NET is given to the function, which says whether FerroUI still has that one.
        if (IsGiven(owner, p))
        {
            _given = $"_ferro.Kept({PlaceOf(owner, p)})";
            try { return Bind(owner, [snake], false, [(_given, p.PropertyType, false)], p.PropertyType, []); }
            finally { _given = null; }
        }
        return InCell(owner, p) ?? Bind(owner, [table.Members.GetValueOrDefault(KeyOf(owner, p.Name, [])) ?? snake, "is_" + snake, "get_" + snake, snake + "_value"], p.GetMethod!.IsStatic, [], p.PropertyType, []);
    }

    /// <summary>A property that is one cell of the object of FerroUI (<c>ferro_cells!</c> there) is read where it is, without a call.</summary>
    private string? InCell(Type owner, PropertyInfo p)
    {
        if (_view != null || p.GetMethod!.IsStatic || FormOf(owner) is not (Form.Element, { } type)) return null;
        if (InPlace(owner, p) is { } place) return $"=> {place};";
        var name = table.Members.GetValueOrDefault(KeyOf(owner, p.Name, [])) ?? AbiModel.Snake(p.Name);
        var function = new[] { name, "is_" + name }.Select(n => model.Members.GetValueOrDefault(type.Path)?.FirstOrDefault(i => i.Name == n && i.Receiver != null)?.Function).FirstOrDefault(static f => f != null);
        if (function == null || !table.Cells.TryGetValue(function, out var cell)) return null;
        var (of, at) = (format(p.PropertyType), $"global::FerroUI.Avalonia.Interop.FerroCells.{cell}(NativeAddress)");
        return p.PropertyType.IsValueType ? $"{{ return *({of}*){at}; }}" : $"{{ return ({of}?)global::Avalonia.AvaloniaObject.At(global::FerroUI.Avalonia.Interop.FerroCells.Object({at})); }}";
    }

    /// <summary>A property FerroUI has at a place of the object (<c>placed</c>): a truth, or a struct, that says with a width that is no number that there is none.</summary>
    public string? InPlace(Type owner, PropertyInfo p)
    {
        if (table.Placed.GetValueOrDefault(owner.FullName ?? "") is not { } places || table.Places.GetValueOrDefault($"{places}.{p.Name}") is not { } kind) return null;
        string read = $"global::FerroUI.Avalonia.Interop.{places}.{p.Name}(Address)";
        if (kind == "bool") return p.PropertyType.FullName == "System.Boolean" ? read : null;
        bool isMissable = p.PropertyType is { IsGenericType: true, IsValueType: true } && p.PropertyType.GetGenericTypeDefinition().FullName == "System.Nullable`1";
        var type = isMissable ? p.PropertyType.GetGenericArguments()[0] : p.PropertyType;
        if (!type.IsValueType || !HasLayout(type)) return null;
        string Cast(string value) => $"global::System.Runtime.CompilerServices.Unsafe.BitCast<global::FerroUI.Avalonia.Interop.{kind}, {format(type)}>({value})";
        return isMissable ? $"{read} is {{ Width: not double.NaN }} there ? {Cast("there")} : null" : Cast(read);
    }

    /// <summary>An index that is none of the list is an error of the caller, not of FerroUI. The function of an object that is known says so itself.</summary>
    private string? AtIndex(Type owner, string? body, ParameterInfo[] index)
        => body != null && !IsKnown(owner) && index is [{ ParameterType.FullName: "System.Int32", Name: { } at }] && owner.GetProperty("Count") != null ? $"{{ if ((uint){Escape(at)} >= (uint)Count) throw new global::System.IndexOutOfRangeException();{body[1..]}" : body;

    /// <summary>The function that subscribes to an event: one without arguments, or one that says them as a number and a text (<paramref name="handler"/>).</summary>
    public string? Event(Type owner, EventInfo e, string handler = "callback")
    {
        if (FormOf(owner).Type is not { } type || model.Members.GetValueOrDefault(type.Path)?.FirstOrDefault(i => i.Name == AbiModel.Snake(e.Name) && i.Function != null) is not { } item) return null;
        if (!IsSubscription(item.Function!, handler)) return null;
        Used.Add(item.Function!);
        return item.Function;
    }

    /// <summary>Whether a function takes a handler, one without arguments where nothing else is said, and gives what ends the subscription.</summary>
    private bool IsSubscription(string function, string handler) => model.Functions[function] is [{ Type: "FerroHandle" }, { Type: var takes }, { Type: "void*" }, { }, { Type: "FerroHandle*" }] && takes == handler;

    /// <summary>Gives an object a value that has no setter in the public API, as a constructor does.</summary>
    public string? Given(Type owner, PropertyInfo p, string value) => Bind(owner, ["set_" + AbiModel.Snake(p.Name)], false, [(value, p.PropertyType, false)], null, []);

    public string? Setter(Type owner, PropertyInfo p)
    {
        var body = SetterOf(owner, p);
        // A value that crosses as its text has no way back: the object keeps what was set. An element has its object as long as somebody in .NET has it.
        return body != null && (IsGiven(owner, p) || IsOwned(owner) && body.EndsWith(" }", StringComparison.Ordinal) && FormOf(p.PropertyType).Form == Form.Element ? PlaceOf(owner, p) : IsOwned(owner) && table.Texts.ContainsKey(p.PropertyType.FullName ?? "") ? Set : -1) is >= 0 and var place ? $"{body[..^2]} _ferro.Keep({place}, value); }}" : body;
    }

    private const int Set = 7;

    private string? SetterOf(Type owner, PropertyInfo p)
        // What was read of a list before is no more.
        => p.GetIndexParameters() is { Length: > 0 } index ? Bind(owner, ["set"], false, [.. index.Select(static i => (i.Name!, i.ParameterType, false)), ("value", p.PropertyType, false)], null, []) is { } sets ? $"{sets[..^2]}{(ItemsOf(owner) != null ? " _ferro.Forget();" : "")} }}" : null
            : table.Net.GetValueOrDefault(KeyOf(owner, "set_" + p.Name, [])) ?? (Field(owner, AbiModel.Snake(p.Name)) is { } field && !p.SetMethod!.IsStatic ? $"=> {field.Name} = {(field.Type == format(p.PropertyType) ? "" : $"({field.Type})")}value;" : Bind(owner, ["set_" + (table.Members.GetValueOrDefault(KeyOf(owner, p.Name, [])) ?? AbiModel.Snake(p.Name)), "set_" + AbiModel.Snake(p.Name)], p.SetMethod!.IsStatic, [("value", p.PropertyType, false)], null, []));

    /// <summary>The fields of a struct with the C layout, in its order, with the types they have in C#.</summary>
    public IEnumerable<(string Name, string Type, string Snake)> Fields(Type owner)
    {
        if (FormOf(owner) is not (Form.Value or Form.Inline, { } type)) yield break;
        foreach (var (c, snake) in model.Structs[type.Struct!])
        {
            var property = owner.GetProperties(BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance).Select(static p => new { p.Name, p.PropertyType })
                .Concat(owner.GetFields(BindingFlags.Public | BindingFlags.Instance).Select(static f => new { f.Name, PropertyType = f.FieldType })).FirstOrDefault(p => AbiModel.Snake(p.Name) == snake);
            var cs = c == "bool" ? "bool" : property is { PropertyType: { IsEnum: true } e } ? e.GetEnumUnderlyingType().FullName == "System.Int32" ? format(e) : "int" : Plain.TryGetValue(c, out var number) ? number
                : property != null && FormOf(property.PropertyType) is (Form.Value, { } inner) && inner.Struct == c ? format(property.PropertyType) : null;
            yield return ((FormOf(owner).Form == Form.Inline ? "_held." : "") + (PublicField(owner, snake)?.Name ?? FieldName(snake)), cs ?? "", snake);
        }
    }

    /// <summary>The field the public API itself has for a value.</summary>
    public static FieldInfo? PublicField(Type owner, string snake) => owner.GetFields(BindingFlags.Public | BindingFlags.Instance).FirstOrDefault(f => AbiModel.Snake(f.Name) == snake);

    private (string Name, string Type, string Snake)? Field(Type owner, string snake)
        => Fields(owner).FirstOrDefault(f => f.Snake == AbiModel.Named(snake)) is { Name: not null } field ? field : null;

    /// <summary>Whether a struct can be declared with the C layout: each of its fields has a type in C#.</summary>
    public bool HasLayout(Type owner)
    {
        if (owner.IsExplicitLayout || FormOf(owner) is not (Form.Value or Form.Inline, { } type) || Fields(owner).ToArray() is not { Length: > 0 } fields || fields.Any(static f => f.Type.Length == 0)) return false;
        _structs[type.Struct!] = owner;
        return true;
    }

    /// <summary>The struct that lies in memory as the one of C does.</summary>
    private string LayoutOf(Type t) => format(t) + (t.IsValueType ? "" : ".Held");

    /// <summary>Whether FerroUI compares a small struct in a way of its own, and not field by field.</summary>
    private bool HasOwnEquality(Type owner)
        => FormOf(owner) is (Form.Value or Form.Inline, { ValueStruct: not null } type) && !type.Derives.Contains("PartialEq", StringComparison.Ordinal) && (model.Members.GetValueOrDefault(type.Path) ?? []).Any(static i => i.Name == "value_equals" && i.ByValue != null);

    /// <summary>The class an assembly calls the C functions through: a method for each. It calls over the table of the library, or, in a program the
    /// library is linked into, the function itself: `IsLinked` is false where code is compiled as it runs, and what makes a program ahead of time puts
    /// the switch in its place, so that one of the two is there. The linker then sees which functions the program calls, and leaves the others out.</summary>
    public string EmitFunctions(string space, IReadOnlyCollection<string> used, IReadOnlyList<string> table, ulong fingerprint)
    {
        var sb = new StringBuilder();
        sb.AppendLine("// <auto-generated>").AppendLine("// Generated by FerroUI.Avalonia.Generator from the headers of the C ABI.").AppendLine("// </auto-generated>");
        sb.AppendLine("#pragma warning disable").AppendLine($"namespace {space}").AppendLine("{").AppendLine("    using FerroUI.Avalonia.Interop;").AppendLine("    internal static unsafe class FerroAbi").AppendLine("    {");
        sb.AppendLine($"        internal const ulong Fingerprint = {fingerprint}UL ^ FerroBound.Layout;");
        sb.AppendLine("        [global::System.Diagnostics.CodeAnalysis.FeatureSwitchDefinition(FerroNative.LinkedSwitch)] internal static bool IsLinked => false;");
        sb.AppendLine("        private static readonly nint* s_table = FerroBound.Table(Fingerprint);");
        sb.AppendLine("        internal static void Check(int status) => FerroNative.Check(status);");
        sb.AppendLine("        internal static void CheckFormat(int status) { if (status != 0) FerroBound.ThrowFormat(status); }");
        sb.AppendLine("        internal static void CheckData(int status) { if (status != 0) FerroBound.ThrowData(status); }");
        sb.AppendLine("        internal static void CheckArgument(int status) { if (status != 0) FerroBound.ThrowArgument(status); }");
        sb.AppendLine("        internal static void CheckOperation(int status) { if (status != 0) FerroBound.ThrowOperation(status); }");
        EmitTurned(sb, used);
        var linked = new StringBuilder();
        // Where code is compiled as it runs, a function the collector is not told about is looked for when a method that names it is compiled, called or
        // not. A method of its own has the name, and only a program the library is linked into calls (and inlines) it.
        var leaves = new StringBuilder();
        foreach (var name in used)
        {
            var ps = model.Functions[name];
            var types = ps.Select(p => CsType(p.Type)).ToArray();
            var names = ps.Select(static p => Escape(p.Name)).ToArray();
            // What a function takes does not say whom it calls: a tick of the clock takes a number and runs every handler. Its source does.
            bool isLeaf = _leaves.Contains(name);
            string declared = string.Join(", ", types.Zip(names, static (t, n) => $"{t} {n}")), given = string.Join(", ", names);
            sb.AppendLine($"        internal static int {name}({declared}) => IsLinked ? Linked.{name}({given}) : ((delegate* unmanaged[{(isLeaf ? "Cdecl, SuppressGCTransition" : "Cdecl")}]<{string.Concat(types.Select(static t => t + ", "))}int>)s_table[{Index(table, name)}])({given});");
            if (isLeaf)
            {
                linked.AppendLine($"            internal static int {name}({declared}) => Leaf.{name}({given});");
                leaves.AppendLine($"            {Import}, global::System.Runtime.InteropServices.SuppressGCTransition] internal static extern int {name}({declared});");
            }
            else linked.AppendLine($"            {Import}] internal static extern int {name}({declared});");
        }
        sb.AppendLine().AppendLine("        private static class Linked").AppendLine("        {").Append(linked).AppendLine("        }");
        if (leaves.Length > 0) sb.AppendLine().AppendLine("        private static class Leaf").AppendLine("        {").Append(leaves).AppendLine("        }");
        sb.AppendLine("    }");
        EmitMaths(sb);
        return sb.AppendLine("}").ToString();
    }

    private const string Import = "[global::System.Runtime.InteropServices.DllImport(FerroNative.LibraryName, ExactSpelling = true)";

    /// <summary>The functions that call nobody (scripts/dotnet_leaves.py).</summary>
    private readonly HashSet<string> _leaves = new(table.Leaves, StringComparer.Ordinal);

    private static int Index(IReadOnlyList<string> table, string name)
    {
        int low = 0, high = table.Count - 1;
        while (low <= high)
        {
            int middle = (low + high) / 2, order = string.CompareOrdinal(table[middle], name);
            if (order == 0) return middle;
            if (order < 0) low = middle + 1; else high = middle - 1;
        }
        throw new KeyNotFoundException(name);
    }

    private string CsType(string c)
    {
        bool pointer = c.EndsWith('*');
        var bare = c.Replace("const ", "").TrimEnd('*');
        var type = bare switch { "FerroHandle" => "ulong", "char" or "bool" => "byte", "callback" or "FerroReleaseFn" or AbiModel.Kept or AbiModel.Weak or AbiModel.Said => "void*", _ => Plain.GetValueOrDefault(bare) };
        if (type != null) return pointer ? type + "*" : type;
        return pointer ? "void*" : _structs.TryGetValue(bare, out var known) ? LayoutOf(known) : _turned.ContainsKey(bare) ? "FerroAbi." + bare : OneNumber(bare) ?? throw new InvalidOperationException($"{c} has no type in C#");
    }

    /// <summary>The table of the library: the functions the generated code calls, in the same order.</summary>
    public string EmitTable(IReadOnlyList<string> functions, ulong order, ulong takes)
    {
        var sb = new StringBuilder();
        sb.AppendLine("//! The functions of the C ABI that the generated code of FerroUI.DotNet calls, in its order.").AppendLine("//! Generated by FerroUI.Avalonia.Generator; do not edit.").AppendLine();
        sb.AppendLine("/// The address of a function.").AppendLine("#[repr(transparent)]").AppendLine("pub struct Bound(*const ());").AppendLine();
        sb.AppendLine("// SAFETY: the addresses of functions, which are the same on every thread.").AppendLine("unsafe impl Sync for Bound {}").AppendLine();
        var absent = new StringBuilder();
        sb.AppendLine($"static TABLE: [Bound; {functions.Count}] = [");
        foreach (var name in functions)
        {
            // Some areas come with any of several features.
            var need = !model.AreaOf.TryGetValue(name, out var area) ? model.NeedOf.GetValueOrDefault(name)
                : table.Features[area].Split(' ') is [var only] ? $"feature = \"{only}\"" : $"any({string.Join(", ", table.Features[area].Split(' ').Select(static one => $"feature = \"{one}\""))})";
            if (need != null)
            {
                var not = need.StartsWith("not(", StringComparison.Ordinal) ? need[4..^1] : $"not({need})";
                sb.AppendLine($"    #[cfg({not})]").AppendLine($"    Bound(absent::{name} as *const ()),").AppendLine($"    #[cfg({need})]");
                absent.AppendLine($"        #[cfg({not})]").AppendLine($"        {name},");
            }
            sb.AppendLine($"    Bound({model.CrateOf[name]}::{(area == null ? "" : area + "::")}{name} as *const ()),");
        }
        sb.AppendLine("];").AppendLine();
        sb.AppendLine("""
            /// What this library was built without, under the names a program it is linked into calls.
            mod absent {
                macro_rules! absent {
                    ($($(#[$without:meta])* $name:ident,)*) => {
                        $($(#[$without])*
                        #[no_mangle]
                        pub extern "C" fn $name() -> ferroui_capi::FerroStatus {
                            crate::managed::not_supported("this library was built without it")
                        })*
                    };
                }

                absent! {
            """).Append(absent).AppendLine("    }").AppendLine("}").AppendLine();
        sb.AppendLine("/// A number for the names of the functions in their order: a function at another place gives another one.").AppendLine($"const ORDER: u64 = {order};");
        sb.AppendLine("/// A number for what they take.").AppendLine($"const TAKES: u64 = {takes};");
        sb.AppendLine("""
            /// A number for what .NET reads and writes in shared memory and calls beside the table: what the bridge wrote for both sides, and `shared.rs` as it is compiled here, which .NET has in C#.
            const SHARED: u64 = crate::managed_calls::LAYOUT ^ number_of(include_str!("shared.rs"));
            /// The number the assemblies of .NET were generated with, too: it differs when the functions, their order, what they take, or the shared memory do.
            pub const FINGERPRINT: u64 = ORDER ^ TAKES ^ SHARED;

            /// The number the bridge has for a text (`number_of` in `check_dotnet_boundary.py`).
            pub(crate) const fn number_of(text: &str) -> u64 {
                let (bytes, mut number, mut at) = (text.as_bytes(), 14695981039346656037_u64, 0);
                while at < bytes.len() {
                    number = (number ^ bytes[at] as u64).wrapping_mul(1099511628211);
                    at += 1;
                }
                number
            }

            /// The version of this library, for a program that was generated for another one, with its number.
            ///
            /// # Safety
            /// `number` is writable.
            #[no_mangle]
            pub unsafe extern "C" fn ferro_avalonia_build(number: *mut u64) -> *const std::ffi::c_char {
                // SAFETY: the caller's.
                unsafe { number.write(FINGERPRINT) };
                crate::managed_calls::VERSION.as_ptr()
            }

            """);
        sb.AppendLine("/// The table, or NULL for code generated for another one.").AppendLine("#[no_mangle]").AppendLine("pub extern \"C\" fn ferro_avalonia_bound(fingerprint: u64) -> *const Bound {");
        sb.AppendLine("    if fingerprint == FINGERPRINT {").AppendLine("        TABLE.as_ptr()").AppendLine("    } else {").AppendLine("        std::ptr::null()").AppendLine("    }").AppendLine("}");
        return sb.ToString();
    }

    /// <summary>Whether FerroUI has a class in a crate the library has with a feature only (<c>features</c>): its number is found by its name.</summary>
    public bool IsBeside(Type t) => FormOf(t).Type is { } type && model.Members.GetValueOrDefault(type.Path)?.Any(i => i.Function != null && model.AreaOf.TryGetValue(i.Function, out var area) && table.Features.ContainsKey(area)) == true;

    /// <summary>A number for the functions in the order of their places, and one for what they take. Both sides compare the two as one, <c>Order ^ Takes</c>.
    /// The first is apart so that <c>check_dotnet_boundary.py</c> finds it again from the names in the table.</summary>
    public (ulong Order, ulong Takes) Fingerprint(IReadOnlyList<string> table)
        => (Hash(table), Hash(table.Select(name => string.Join(",", model.Functions[name].Select(static p => p.Type)))));

    private static ulong Hash(IEnumerable<string> texts) => string.Join(";", texts).Aggregate(14695981039346656037, static (hash, c) => unchecked((hash ^ c) * 1099511628211));

    /// <summary>A member as the table names it: <c>Avalonia.Media.Color.ToHsl(Byte,Byte,Byte,Byte)</c>.</summary>
    public static string KeyOf(Type owner, string name, ParameterInfo[] parameters) => $"{owner.FullName}.{name}({string.Join(",", parameters.Select(static p => p.ParameterType.Name))})";

    /// <summary>The type a parameter passes: <c>in</c> takes a value as well.</summary>
    private static Type Passed(ParameterInfo p) => p.ParameterType.IsByRef && p.IsIn && !p.IsOut ? p.ParameterType.GetElementType()! : p.ParameterType;

    /// <summary>The exception the official code of a method throws itself, when it is one only.</summary>
    public Func<MethodBase, string?>? Refuses { get; set; }

    public string? Method(Type owner, MethodInfo m)
    {
        if (_view is null && table.Views.ContainsKey(owner.FullName ?? "")) return InViews(owner, () => Method(owner, m));
        _settable = null;
        var key = KeyOf(owner, m.Name, m.GetParameters());
        if (table.Net.TryGetValue(key, out var net)) return net;
        if (m.IsGenericMethod) return No("generic method");
        if (Following(owner) is { } item) return Followed(owner, m, item);
        if ((Keyed(owner, m) ?? Copied(owner, m)) is { } shaped) return shaped;
        if (m.Name == "GetEnumerator" && m.GetParameters().Length == 0 && ItemsOf(owner) is { } items) return $"=> ((global::System.Collections.Generic.IEnumerable<{format(items)}>)Items).GetEnumerator();";
        var snake = table.Members.GetValueOrDefault(key) ?? AbiModel.Snake(m.Name);
        if (m.Name == "Deconstruct" && m.GetParameters() is { Length: > 1 } parts && parts.All(p => p.IsOut && owner.GetProperties().Any(o => o.Name.Equals(p.Name, StringComparison.OrdinalIgnoreCase))))
            return "{ " + string.Join(" ", parts.Select(p => $"{Escape(p.Name!)} = this.{owner.GetProperties().First(o => o.Name.Equals(p.Name, StringComparison.OrdinalIgnoreCase)).Name};")) + " }";
        var ps = m.GetParameters().Select(static p => (p.Name!, ParameterType: Passed(p), p.IsOut)).ToArray();
        if (table.Formats.Contains(owner.FullName!) && FormatOf(owner, m, ps, snake) is { } provides) return provides;
        // An event without arguments of its own is raised without them.
        if (m.Name.StartsWith("Raise", StringComparison.Ordinal) && ps is [{ ParameterType.FullName: "System.EventArgs" }]) ps = [];
        var returns = m.ReturnType.FullName == "System.Void" ? null : m.ReturnType;
        // What FerroUI waits for is a task of .NET, for objects that belong to no thread; what an interface has a task for and FerroUI does at once is done then.
        if ((_isPromised || IsOwned(owner)) && m.ReturnType.Namespace == "System.Threading.Tasks" && Bind(owner, [snake], m.IsStatic, ps, m.ReturnType, []) is { } told) return told;
        if ((_isPromised || IsOwned(owner)) && m.ReturnType is { Namespace: "System.Threading.Tasks", Name: "Task" or "Task`1" })
        {
            var gives = m.ReturnType.IsGenericType ? m.ReturnType.GetGenericArguments()[0] : null;
            if (Bind(owner, [Awaited(snake)], m.IsStatic, ps, gives, ["_"]) is not { } does) return null;
            const string Task = "global::System.Threading.Tasks.Task";
            return !_isPromised ? $"=> {Task}.Run(() => {(does.StartsWith("=> ", StringComparison.Ordinal) ? does["=> ".Length..^1] : does)});"
                : gives == null ? $"{{ Now(); return {Task}.CompletedTask; void Now() {does} }}" : $"{{ return {Task}.FromResult(Now()); {format(gives)} Now() {does} }}";
        }
        if (_isPromised && m.ReturnType.Name == "IAsyncEnumerable`1") snake = Awaited(snake);
        // One that is only described has nothing to give back, and can be used on.
        if (m.Name == "Dispose" && ps.Length == 0 && IsDescribed(owner) && Bind(owner, [snake], false, [], null, []) is { } ends) return $"{{ if (_ferro is null) return; {ends["{ ".Length..]}";
        if (Bind(owner, [snake], m.IsStatic, ps, returns, ["_"]) is { } body) return Refuses?.Invoke(m) == "ArgumentException" ? body.Replace("CheckFormat(", "CheckArgument(", StringComparison.Ordinal) : body;
        // A static method that takes the instance: the original has both forms of some.
        var why = Why;
        if (m.IsStatic && ps.Length > 0 && ps[0].ParameterType == owner && !ps[0].IsOut
            && owner.GetMethods().FirstOrDefault(o => !o.IsStatic && !o.IsGenericMethod && o.Name == m.Name && o.GetParameters().Select(static p => p.ParameterType).SequenceEqual(ps.Skip(1).Select(static p => p.ParameterType))) is { })
            return $"=> {Escape(ps[0].Item1)}.{m.Name}({string.Join(", ", ps.Skip(1).Select(static p => Escape(p.Item1)))});";
        return No(why);
    }

    private static string Awaited(string snake) => snake.EndsWith("_async", StringComparison.Ordinal) ? snake[..^"_async".Length] : snake;

    /// <summary>Whether what goes wrong is that a text names no member of an enumeration, for which .NET has another exception than for a wrong form.</summary>
    private bool IsOfEnumeration(string output)
        => output.LastIndexOf("::Parse", StringComparison.Ordinal) is > 0 and var at && output.EndsWith("Error>", StringComparison.Ordinal) && model.TypesByName.GetValueOrDefault(output[(at + "::Parse".Length)..^"Error>".Length])?.Exists(static type => type.Kind == "enum") == true;

    /// <summary>The fields of the struct of FerroUI with the name of a class, in their order.</summary>
    public string[] FieldsOf(Type t) => model.TypesByName.GetValueOrDefault(t.Name)?.FirstOrDefault(static type => type.Fields.Length > 0)?.Fields ?? [];

    /// <summary>What <c>net</c> says of a method or, as <c>new</c>, of a constructor.</summary>
    public string? Net(Type owner, MethodBase m, string? name = null) => table.Net.GetValueOrDefault(KeyOf(owner, name ?? m.Name, m.GetParameters()));

    /// <summary>A static method for an object or a member of an enumeration, as one of its type: a static class may have those of several types.</summary>
    public string? Extension(MethodInfo m)
        => m.IsGenericMethod || !m.IsStatic || m.GetParameters() is not [{ } self, .. var rest] || !table.Extends.TryGetValue(m.DeclaringType!.FullName!, out var all) || all.Split('|').FirstOrDefault(one => one == self.ParameterType.FullName) is not { } of ? No("no method for an object")
            : Bind(self.ParameterType, [AbiModel.Snake(m.Name)], false, rest.Select(static p => (p.Name!, Passed(p), p.IsOut)).ToArray(), m.ReturnType.FullName == "System.Void" ? null : m.ReturnType, ["_"], self: Escape(self.Name!), by: m.DeclaringType!.Name) is not { } body ? null
            // Nothing is found for no object.
            : rest.FirstOrDefault(p => p.ParameterType.FullName == of) is { } other && (!m.ReturnType.IsValueType || Nullable(m.ReturnType) != null || m.ReturnType.FullName == "System.Boolean") ? $"{{ if ({Escape(self.Name!)} is null || {Escape(other.Name!)} is null) return default;{body[1..]}" : body;

    /// <summary>What the object of FerroUI does when a callback of a platform is called: its method `handle_…`, as a lambda.</summary>
    public string? Handler(Type owner, PropertyInfo callback)
    {
        if (table.Net.TryGetValue(KeyOf(owner, callback.Name, []), out var net)) return net;
        var call = callback.PropertyType.GetMethod("Invoke")!;
        var ps = call.GetParameters().Select(static p => (p.Name!, p.ParameterType, false)).ToArray();
        return Bind(owner, ["handle_" + AbiModel.Snake(callback.Name)], false, ps, call.ReturnType.FullName == "System.Void" ? null : call.ReturnType, []) is { } body
            ? $"({string.Join(", ", ps.Select(static p => Escape(p.Item1)))}) => {ElementBinder.Entered(body)}" : null;
    }

    public string? Constructor(Type owner, ConstructorInfo c)
    {
        var ps = c.GetParameters();
        var key = KeyOf(owner, "new", ps);
        if (table.Net.TryGetValue(key, out var net)) return net;
        // What only sets the fields is no call.
        if (HasLayout(owner) && Fields(owner).ToArray() is var fields && ps.Length == fields.Length && ps.Select(p => FieldOf(fields, p)).ToArray() is var set && set.All(static name => name != null) && set.Distinct().Count() == set.Length)
            return "{ " + string.Join(" ", ps.Zip(set, (p, name) => $"{(owner.IsValueType ? "this." : "")}{name} = {Escape(p.Name!)};")) + " }";
        var body = Bind(owner, [table.Members.GetValueOrDefault(key) ?? "new"], true, ps.Select(static p => (p.Name!, Passed(p), p.IsOut)).ToArray(), owner, [""], isConstructor: true);
        if (Following(owner) != null && body != null) body = body[..^2] + " Follow(); }";
        return Refuses?.Invoke(c) == "ArgumentException" ? body?.Replace("FerroAbi.Check(", "FerroAbi.CheckArgument(", StringComparison.Ordinal) : body;
    }

    /// <summary>What a constructor of an element does with what it takes, after the one that takes nothing: the function <c>members</c> names for it.</summary>
    public string? Continued(Type owner, ConstructorInfo c)
        => FormOf(owner).Form == Form.Element && table.Members.GetValueOrDefault(KeyOf(owner, "new", c.GetParameters())) is { } name
            && Bind(owner, [name], false, c.GetParameters().Select(static p => (p.Name!, Passed(p), p.IsOut)).ToArray(), null, []) is { } body ? ElementBinder.Entered(body) : null;

    /// <summary>The field a parameter of a constructor sets: the one of its name, or the only one of its type whose name ends with it, as `key_modifiers` for `modifiers`.</summary>
    private string? FieldOf((string Name, string Type, string Snake)[] fields, ParameterInfo p)
    {
        var (snake, type) = (AbiModel.Snake(p.Name!), format(p.ParameterType));
        return fields.FirstOrDefault(f => f.Snake == snake && f.Type == type).Name ?? (fields.Where(f => f.Type == type).ToArray() is [var only] && only.Snake.EndsWith("_" + snake, StringComparison.Ordinal) ? only.Name : null);
    }

    private static readonly Dictionary<string, string> Operators = new(StringComparer.Ordinal)
    {
        ["op_Addition"] = "add", ["op_Subtraction"] = "sub", ["op_Multiply"] = "mul", ["op_Division"] = "div", ["op_Modulus"] = "rem", ["op_UnaryNegation"] = "neg",
    };

    /// <summary>An operator: one of FerroUI with its operands, or the same with the operands the other way round.</summary>
    public string? Operator(Type owner, MethodInfo m)
    {
        var ps = m.GetParameters();
        if (IsOwned(owner) || FormOf(owner).Form == Form.Inline) return OwnedComparison(owner, m);
        if (m.Name is "op_Equality" or "op_Inequality") return $"=> {(m.Name == "op_Inequality" ? "!" : "")}{Escape(ps[0].Name!)}.Equals({Escape(ps[1].Name!)});";
        if (!Operators.TryGetValue(m.Name, out var name)) return No("operator " + m.Name);
        if (ps[0].ParameterType != owner && HasLayout(ps[0].ParameterType)) return Operate(ps[0].ParameterType, m, name);
        if (ps[0].ParameterType != owner)
            return ps.Length == 2 && ps[1].ParameterType == owner && name == "mul" && owner.GetMethods().Any(o => o.Name == m.Name && o.GetParameters() is [var a, var b] && a.ParameterType == owner && b.ParameterType == ps[0].ParameterType)
                ? $"=> {Escape(ps[1].Name!)} * {Escape(ps[0].Name!)};" : No("operands");
        return Operate(owner, m, name);
    }

    private string? Operate(Type owner, MethodInfo m, string name)
    {
        var ps = m.GetParameters();
        var right = ps.Length < 2 || ps[1].ParameterType == owner ? "" : "_" + (Numbers.TryGetValue(ps[1].ParameterType.FullName ?? "", out var number) ? RustNumbers[number.Cs] : AbiModel.Snake(ps[1].ParameterType.Name));
        return Bind(owner, [$"operator_{name}{right}"], false, ps.Skip(1).Select(static p => (p.Name!, p.ParameterType, false)).ToArray(), m.ReturnType, [], self: Escape(ps[0].Name!));
    }

    private static readonly Dictionary<string, string> RustNumbers = new(StringComparer.Ordinal) { ["double"] = "f64", ["float"] = "f32", ["int"] = "i32", ["uint"] = "u32", ["long"] = "i64", ["ulong"] = "u64", ["byte"] = "u8" };

    /// <summary>A conversion between structs of the same numbers.</summary>
    public string? Conversion(Type owner, MethodInfo m)
    {
        var from = m.GetParameters()[0];
        if (table.Net.TryGetValue(KeyOf(owner, m.Name, m.GetParameters()), out var net)) return net;
        if (HasLayout(from.ParameterType) && HasLayout(m.ReturnType) && Fields(from.ParameterType).Select(static f => f.Type).ToArray() is var given && m.ReturnType.GetConstructors().FirstOrDefault(c => c.GetParameters().Select(p => format(p.ParameterType)).SequenceEqual(given)) != null)
            return $"=> new({string.Join(", ", from.ParameterType.GetProperties().Where(p => Field(from.ParameterType, AbiModel.Snake(p.Name)) != null).OrderBy(p => Fields(from.ParameterType).Select(static f => f.Snake).ToList().IndexOf(AbiModel.Snake(p.Name))).Select(p => $"{Escape(from.Name!)}.{p.Name}"))});";
        // A struct of one number is that number, and a text makes what has a constructor for it.
        if (HasLayout(from.ParameterType) && Fields(from.ParameterType).ToArray() is [var only] && Numbers.ContainsKey(m.ReturnType.FullName ?? "")) return $"=> ({format(m.ReturnType)}){Escape(from.Name!)}.{only.Name};";
        if ((IsOwned(m.ReturnType) || HasLayout(m.ReturnType)) && m.ReturnType.GetConstructors().Any(c => c.GetParameters() is [var one] && Passed(one) == from.ParameterType)) return $"=> new({Escape(from.Name!)});";
        if (from.ParameterType.GetMethods().FirstOrDefault(o => !o.IsStatic && o.GetParameters().Length == 0 && o.ReturnType == m.ReturnType) is { } made) return $"=> {Escape(from.Name!)}.{made.Name}();";
        return No("conversion");
    }

    private static bool HasTypedEquals(Type owner) => owner.GetMethods().Any(m => m.Name == "Equals" && m.GetParameters() is [{ } one] && one.ParameterType == owner);

    /// <summary>What compares structs with the C layout: their fields.</summary>
    public string? Comparison(Type owner, MethodInfo m)
    {
        var ps = m.GetParameters();
        if (IsOwned(owner)) return OwnedComparison(owner, m);
        if (HasOwnEquality(owner) && OwnedComparison(owner, m) is { } compared) return compared;
        // A record finds NaN equal to itself.
        bool isRecord = ShimEmitter.IsRecord(owner);
        if (m.Name == "Equals" && ps is [var one]) return one.ParameterType == owner ? $"=> {(owner.IsValueType ? "" : $"{Escape(one.Name!)} is not null && ")}{string.Join(" && ", Fields(owner).Select(f => isRecord ? $"{f.Name}.Equals({Escape(one.Name!)}.{f.Name})" : $"{f.Name} == {Escape(one.Name!)}.{f.Name}"))};"
            : one.ParameterType.FullName == "System.Object" ? $"=> {Escape(one.Name!)} is {format(owner)} other && Equals(other);" : null;
        var fields = Fields(owner).Select(static f => f.Name).ToArray();
        // A struct of one number has the order and the hash of the number.
        if (m.Name == "CompareTo" && ps is [var with] && with.ParameterType == owner && IsNumber(owner)) return $"=> {fields[0]}.CompareTo({Escape(with.Name!)}.{fields[0]});";
        if (m.Name != "GetHashCode" || ps.Length > 0) return null;
        if (IsNumber(owner)) return $"=> {fields[0]}.GetHashCode();";
        return fields.Length <= 8 ? $"=> global::System.HashCode.Combine({string.Join(", ", fields)});"
            : $"=> global::System.HashCode.Combine({string.Join(", ", fields.Take(7))}, global::System.HashCode.Combine({string.Join(", ", fields.Skip(7).Take(8))}));";
    }

    /// <summary>Whether a struct with the C layout is one number.</summary>
    public bool IsNumber(Type owner)
        => owner.GetFields(BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance) is [{ FieldType: { IsPrimitive: true } type }] && Numbers.ContainsKey(type.FullName!) && Fields(owner).Count() == 1;

    public static string FieldName(string snake) => "_" + snake;

    private string? No(string why) { Why = why; return null; }

    /// <summary>Whether the library of this package has the function of a member.</summary>
    private bool IsOwn(AbiItem item) => item.Function != null && model.CrateOf.GetValueOrDefault(item.Function) ?.StartsWith(AbiModel.Own, StringComparison.Ordinal) == true;

    /// <summary>Whether the objects of a class are the library's of this package (<c>ours</c>).</summary>
    private bool IsOurs(Type t)
    {
        for (var of = t; of != null; of = of.BaseType) if (table.Ours.Contains(of.FullName ?? "")) return true;
        return false;
    }

    private string? Bind(Type owner, string[] names, bool isStatic, (string Name, Type Type, bool IsOut)[] parameters, Type? returns, string[] prefixes, bool isConstructor = false, string? self = null, string? by = null)
    {
        var (form, type) = _view is { } view ? (Form.Owned, view.Type) : FormOf(owner);
        if (form == Form.None) return No(type == null ? "no such type" : $"type is a {type.Kind}");
        var items = model.Members.GetValueOrDefault(type!.Path) ?? [];
        // The methods another crate adds to a class are those of an interface with the name of the class that has them in .NET.
        if (by != null && model.TypesByName.GetValueOrDefault(by) is [{ Kind: "trait", Path: var path }]) items = [.. items, .. model.Members.GetValueOrDefault(path) ?? []];
        // A type whose functions take the object as `this` has its methods there: the object is one of an interface.
        if (_view != null && !isStatic && items.Select(static i => i.Receiver == null && i.Parameters is [{ Name: "this" }, .. var rest] ? i with { Receiver = "&self", Parameters = rest } : null).OfType<AbiItem>().ToList() is { Count: > 0 } methods) items = [.. items.Where(IsOwn), .. methods];
        // What the library of this package has for a class is for the classes below it too.
        for (var above = form == Form.Element ? owner.BaseType : null; above != null; above = above.BaseType)
            if (FormOf(above).Type is { } theirs) items = [.. items, .. (model.Members.GetValueOrDefault(theirs.Path) ?? []).Where(IsOwn)];
        if (IsOurs(owner))
        {
            items = [.. items.Where(IsOwn)];
            for (var above = owner; !isStatic && table.Ours.Contains(above.FullName!) == false; above = above.BaseType!) items = [.. items, .. (model.Members.GetValueOrDefault(FormOf(above.BaseType!).Type!.Path) ?? []).Where(IsOwn)];
        }
        var all = items.Where(i => i.Function != null && (i.Receiver == null) == isStatic).ToList();
        // The form that fits best: the name with the parameters of the same names first.
        var exact = names.SelectMany(n => all.Where(i => i.Name == n)).ToList();
        // Another name of the same method says what it takes: its parameters have the same names.
        var near = all.Where(i => !exact.Contains(i) && (!isConstructor || i.Kind == "constructor") && prefixes.Any(p => p == "_" ? i.Name.StartsWith(names[0] + "_", StringComparison.Ordinal) : i.Name.StartsWith(p, StringComparison.Ordinal))
            && i.Parameters.Length == parameters.Count(static p => !p.IsOut) && i.Parameters.Select(static p => p.Name).SequenceEqual(parameters.Where(static p => !p.IsOut).Select(static p => AbiModel.Snake(p.Name)))).ToList();
        if (exact.Count + near.Count == 0)
            return No(items.Any(i => names.Contains(i.Name)) ? items.Any(i => names.Contains(i.Name) && i.Function != null) ? "static or not" : "no C function" : "no such member");
        string why = "";
        if (form == Form.Value || isStatic)
            foreach (var item in exact.Concat(near))
                if (InPlace(owner, item, parameters, returns, isConstructor, self, () => Called(item)) is { } written) return written;
        foreach (var item in exact.Concat(near))
            if (Called(item) is { } body) return body;
        return No(why);

        // The call of a function, with the structs in it by value where FerroUI has that form.
        string? Called(AbiItem item)
        {
            foreach (var way in new[] { item.ByValue != null ? item with { Function = item.ByValue } : null, item }.OfType<AbiItem>())
            {
                if (Call(owner, form, type, way, parameters, returns, isConstructor, self) is { } body) { Used.Add(way.Function!); return body; }
                why = why.Length == 0 ? Why : why;
            }
            return null;
        }
    }

    // ---- A call ------------------------------------------------------------------------------------------------------------

    private sealed class Writer
    {
        public readonly List<string> Before = [], Fixed = [], Arguments = [], After = [];
        public int Names, Results;
        public bool Text, IsOwn, OfElement;
        /// <summary>The object that keeps what the function is given of .NET, for as long as FerroUI has it.</summary>
        public string Keeper = "global::Avalonia.KeptValues.All";
        public string Name(string of) => $"{new string(of.TrimStart('@').TakeWhile(static c => char.IsLetterOrDigit(c) || c == '_').ToArray())}_{Names++}";
    }

    private string? Call(Type owner, Form form, AbiType type, AbiItem item, (string Name, Type Type, bool IsOut)[] parameters, Type? returns, bool isConstructor, string? instance)
    {
        if (!model.Functions.TryGetValue(item.Function!, out var declared)) return No("not in a header");
        if (model.AreaOf.TryGetValue(item.Function!, out var area) && !table.Features.ContainsKey(area)) return No("not in the library");
        var c = new Queue<AbiParameter>(declared);
        // The members of an enumeration have the numbers of .NET in an own function.
        var w = new Writer { IsOwn = IsOwn(item), OfElement = form == Form.Element };
        if (form == Form.Element && item.Receiver != null && instance == null) w.Keeper = "this";
        if (item.Receiver != null)
        {
            if (c.Count == 0) return No("no receiver");
            var self = c.Dequeue();
            if (form is Form.Value or Form.Inline)
            {
                if (self.Type != $"const {type.Struct}*" && self.Type != type.Struct + "*") return No("receiver " + self.Type);
                if (instance != null) w.Arguments.Add("&" + instance);
                else if (form == Form.Inline) { w.Fixed.Add($"fixed ({LayoutOf(owner)}* __self = &_held)"); w.Arguments.Add("__self"); }
                else { w.Fixed.Add($"fixed ({format(owner)}* __self = &this)"); w.Arguments.Add("__self"); }
            }
            else if (self.Type == "FerroHandle" && instance == null && _view == null && table.Temporary.ContainsKey(owner.FullName ?? "")) Temporary(w, owner, "this", false);
            else if (self.Type == "FerroHandle")
            {
                var handle = instance != null ? $"FerroBound.NotNull({instance}).FerroHandle" : _view?.Handle ?? "FerroHandle";
                if (_view != null && handle.EndsWith(')')) { w.Before.Add($"using var __view = {handle};"); handle = "__view.Handle"; }
                w.Arguments.Add(form == Form.Element ? Sent(w, handle) : handle);
                if (form == Form.Owned) w.After.Insert(0, instance != null ? $"global::System.GC.KeepAlive({instance}{(owner.IsValueType ? "._ferro" : "")});" : _view != null ? "global::System.GC.KeepAlive(this);" : "global::System.GC.KeepAlive(_ferro);");
            }
            else if (form == Form.Enum && instance != null && Plain.ContainsKey(self.Type) && Converted(owner, instance, true) is { } member) w.Arguments.Add(member);
            else return No("receiver " + self.Type);
        }
        if (item.Receiver == null && parameters.Any(static p => p.Type.FullName == "System.String") && table.First.TryGetValue(owner.FullName ?? "", out var does)) w.Before.Add($"{does}();");
        // What a stream gets is written into it at the end: the bytes the function gives under its name.
        var written = IsOwn(item) && declared is [.., { Type: "FerroSlice*", Name: var into }] ? parameters.FirstOrDefault(p => p.Type.FullName == "System.IO.Stream" && AbiModel.Snake(p.Name) == into).Name : null;
        var taken = parameters.Where(p => !p.IsOut && p.Name != written).ToArray();
        // FerroUI takes the numbers of a struct one by one, under their names: contains(x, y) for Contains(Point).
        if (taken.Length < item.Parameters.Length || IsOwn(item) && taken.Zip(item.Parameters).Any(static pair => AsksOne(pair.First.Type, pair.First.Name, pair.Second)))
        {
            var expanded = new List<(string Name, Type Type, bool IsOut)>();
            foreach (var p in taken)
            {
                var fields = HasLayout(p.Type) ? Fields(p.Type).ToArray() : [];
                // One value of an object that need not be there, as nothing it says need be.
                if (IsOwn(item) && item.Parameters.ElementAtOrDefault(expanded.Count) is { } one && AsksOne(p.Type, p.Name, one) && Asked(p.Type, Escape(p.Name), item.Parameters[expanded.Count..], true).Length == 1)
                    expanded.Add(Asked(p.Type, Escape(p.Name) + (one.Shape == "option<>" ? "?" : ""), [one], true)[0]);
                else if (fields.Length == 0 && (p.Type.IsClass || p.Type.IsInterface && IsOwn(item) || p.Type.IsValueType && !p.Type.IsPrimitive && !p.Type.IsEnum) && Asked(p.Type, Escape(p.Name), item.Parameters[expanded.Count..], IsOwn(item)) is { Length: > 1 } asked)
                {
                    // What FerroUI asks of an object of .NET: matches(key, key_modifiers) for Matches(KeyEventArgs).
                    if (!p.Type.IsValueType) w.Before.Add(returns?.FullName == "System.Boolean" ? $"if ({Escape(p.Name)} is null) return false;" : $"global::System.ArgumentNullException.ThrowIfNull({Escape(p.Name)});");
                    expanded.AddRange(asked);
                }
                else if (fields.Length > 0 && item.Parameters.Skip(expanded.Count).Take(fields.Length).Select(static i => i.Name).SequenceEqual(fields.Select(static f => f.Snake)))
                    expanded.AddRange(fields.Select(f => p.Type.GetProperties().First(o => AbiModel.Snake(o.Name) == f.Snake)).Select(o => ($"{Escape(p.Name)}.{o.Name}", o.PropertyType, false)));
                else expanded.Add(p);
            }
            taken = [.. expanded];
        }
        // The event a method is called for is the one FerroUI is handling, and FerroUI has it.
        // Nor does it get what the original does not even name.
        if (taken.Length > item.Parameters.Length && IsOwn(item)) taken = Array.FindAll(taken, p => p.Name != "_" && !IsEvent(p.Type) || item.Parameters.Any(i => i.Name == AbiModel.Snake(p.Name)));
        if (taken.Length != item.Parameters.Length) return No("parameters");
        for (int i = 0; i < taken.Length; i++)
            if (!In(w, c, taken[i].Type, item.Parameters[i].Shape, Escape(taken[i].Name))) return null;
        var results = parameters.Where(static p => p.IsOut).ToArray();
        string? last = null;
        if (isConstructor)
        {
            if (c.Count == 0) return No("constructor returns nothing");
            var self = c.Dequeue();
            if (form == Form.Value && self.Type == type.Struct + "*") { w.Before.Add($"{format(owner)} __result;"); w.Arguments.Add("&__result"); last = "this = __result;"; }
            else if (form == Form.Inline && self.Type == type.Struct + "*") { w.Before.Add($"{LayoutOf(owner)} __result;"); w.Arguments.Add("&__result"); last = "_held = __result;"; }
            else if (form == Form.Owned && IsOwned(owner) && self.Type == "FerroHandle*") { w.Before.Add("ulong __result;"); w.Arguments.Add("&__result"); last = $"_ferro = {Owning(owner, "__result")};"; }
            else return No("constructor of " + form);
            w.Results = 1;
            // What it gives beside the object are values of that (`FactsOf`).
            while (c.Count > 0)
            {
                if (form != Form.Owned || owner.GetProperties().FirstOrDefault(p => p is { SetMethod: null, PropertyType.IsValueType: true } && Fact + AbiModel.Snake(p.Name) == c.Peek().Name) is not { } fact) return No("constructor returns " + c.Peek().Type);
                if (Out(w, c, fact.PropertyType, "present") is not { } value) return null;
                last += $" {FieldName(AbiModel.Snake(fact.Name))} = {value};";
            }
        }
        else if (results.Length > 0)
        {
            // bool TryGet(…, out T value), or several results: the first is what the method returns.
            bool tries = returns?.FullName == "System.Boolean" && (c.Any(static p => p.Name == "present") || item.Output.Contains("option<", StringComparison.Ordinal));
            string? first = null;
            // An object made of several values has all but those of the parameters.
            if (returns != null && !tries && IsOwn(item) && c.Count > results.Length + 1 && Together(w, new(c.SkipLast(results.Length)), returns) is { } together)
            {
                first = together;
                while (c.Count > results.Length) c.Dequeue();
            }
            if (returns != null && !tries && first == null && (first = Out(w, c, returns, null)) == null) return null;
            List<((string Name, Type Type, bool IsOut) Result, string Value)> given = [];
            foreach (var result in results)
            {
                if (Out(w, c, result.Type.GetElementType()!, "present") is not { } value) return null;
                given.Add((result, value));
            }
            if (tries)
            {
                // Where nothing is found FerroUI writes nothing: the result is the default of its type then.
                if (c.Count > 0 && c.Peek().Name == "present") given = [.. given.Select(static one => one.Value.Contains("__present", StringComparison.Ordinal) ? one : (one.Result, $"__present != 0 ? {one.Value} : default{(one.Result.Type.GetElementType()!.IsValueType ? "" : "!")}"))];
                // A text that is not there is none that can be read.
                w.Before.RemoveAll(static s => s.Contains("ThrowIfNull", StringComparison.Ordinal));
                foreach (var (p, _) in taken.Zip(item.Parameters).Where(static pair => pair.First.Type.FullName == "System.String" && !pair.Second.Shape.Contains("option<", StringComparison.Ordinal))) w.Before.Insert(0, $"if ({Escape(p.Name)} == null) {{ {string.Concat(results.Select(static o => $"{Escape(o.Name)} = default; "))}return false; }}");
                if (c.Count > 0 && c.Peek().Name == "present") { c.Dequeue(); if (!w.Before.Contains("byte __present = 1;")) w.Before.Add("byte __present = 1;"); w.Arguments.Add("&__present"); first = "__present != 0"; }
                else first ??= "__result != 0";
            }
            last += string.Concat(given.Select(static one => $"{Escape(one.Result.Name)} = {one.Value}; "));
            if (first != null) last += $"return {first};";
        }
        else if (returns == null && IsOwn(item) && c.Count == 1 && c.Peek() is { Name: "drawn", Type: "FerroSlice*" })
        {
            w.Before.Add("global::FerroUI.Avalonia.Interop.FerroSlice __drawn = default;");
            w.Arguments.Add("&__drawn");
            return Drawn(owner, w, $"FerroAbi.{item.Function}({string.Join(", ", w.Arguments)})");
        }
        else if (IsOwn(item) && c.Count == 3 && c.Peek() is { Name: "completed", Type: "callback" })
        {
            // What FerroUI does later ends a task, on the thread that does it. Who waits for it goes on with a job of its own: FerroUI is still at work there.
            var gives = returns is { IsGenericType: true } ? returns.GetGenericArguments()[0] : null;
            if (returns?.Namespace != "System.Threading.Tasks" || (gives is null ? "null" : Made(gives, "handle")) is not { } made) return No("no task");
            c.Clear();
            w.Before.Add($"var __task = new global::System.Threading.Tasks.TaskCompletionSource<{(gives is null ? "object" : format(gives))}>({(table.AtOnce.Contains(owner.FullName ?? "") ? "" : "global::System.Threading.Tasks.TaskCreationOptions.RunContinuationsAsynchronously")});");
            w.Arguments.AddRange(["global::FerroUI.Avalonia.Interop.FerroEvent.Ended", $"global::FerroUI.Avalonia.Interop.FerroKnown.Ends(__task, static handle => {made})", "global::FerroUI.Avalonia.Interop.FerroEvent.Released"]);
            last = returns.IsValueType ? "return new(__task.Task);" : "return __task.Task;";
        }
        else if (written != null)
        {
            c.Dequeue();
            w.Before.Insert(0, $"global::System.ArgumentNullException.ThrowIfNull({Escape(written)});");
            w.Before.Add("global::FerroUI.Avalonia.Interop.FerroSlice __bytes;");
            w.Arguments.Add("&__bytes");
            last = $"{Escape(written)}.Write(__bytes.Take<byte>());";
        }
        else if (returns == null) { if (c.Count > 0) return No("returns " + c.Peek().Type); }
        // A method that gives an object of its class where FerroUI gives nothing gives its own.
        else if (c.Count == 0 && returns == owner && form == Form.Owned && item.Receiver != null && instance == null) last = "return this;";
        else if (IsOwn(item) && c.Count == 1 && c.Peek() is { Name: "pairs", Type: "FerroSlice*" } && Paired(w, returns) is { } pairs) { c.Dequeue(); last = pairs; }
        else if (IsOwn(item) && c.Count == 1 && c.Peek() is { Name: "items", Type: "FerroSlice*" } && returns.GetProperty("Current")?.PropertyType is { IsValueType: true } current)
        {
            c.Dequeue();
            w.Before.Add("global::FerroUI.Avalonia.Interop.FerroSlice __items;");
            w.Arguments.Add("&__items");
            last = $"return new(__items.Take<{format(current)}>());";
        }
        else if (IsOwn(item) && Together(w, c, returns) is { } together) last = $"return {together};";
        else
        {
            if ((OutParts(w, c, returns) ?? Out(w, c, returns, null)) is not { } value) return null;
            // A value that was given comes back as the object it was given as.
            if (item.Receiver == null && !returns.IsValueType && IsOwned(returns) && parameters.Where(p => !p.IsOut && p.Type == returns).Select(static p => Escape(p.Name)).ToArray() is { Length: > 0 } given)
                value = $"FerroBound.Same({value}, {string.Join(", ", given)})";
            // What FerroUI made of a value of .NET has that value with it, where a member gives it (`kept`): the properties of an image that was imported.
            if (returns.IsInterface && table.Backed.TryGetValue(returns.FullName ?? "", out var by))
                foreach (var one in returns.GetProperties().Where(one => table.Kept.GetValueOrDefault($"{returns.FullName}.{one.Name}") == BindTable.Given))
                    if (parameters.FirstOrDefault(p => !p.IsOut && p.Type == one.PropertyType && AbiModel.Snake(p.Name) == AbiModel.Snake(one.Name)).Name is { } from)
                        value = value.Replace($"new global::{returns.Namespace}.{by}(__result)", $"new global::{returns.Namespace}.{by}(__result) {{ {one.Name} = {Escape(from)} }}", StringComparison.Ordinal);
            // An own function gives no object where the one it is asked of stays as it is.
            if (item.Receiver != null && IsOwn(item) && returns == owner) value = value.Replace($"default({format(owner)})", "this", StringComparison.Ordinal);
            last = $"return {value};";
        }
        if (c.Count > 0) return No("rest " + c.Peek().Type);
        var sb = new StringBuilder("{ ");
        foreach (var s in w.Before) sb.Append(s).Append(' ');
        if (w.Text) sb.Append("int __status; ");
        foreach (var s in w.Fixed) sb.Append(s).Append(' ');
        var call = $"FerroAbi.{item.Function}({string.Join(", ", w.Arguments)})";
        var check = item.Output.Contains("AutomationError", StringComparison.Ordinal) ? "CheckOperation" : IsOfEnumeration(item.Output) ? "CheckArgument" : item.Name.StartsWith("parse", StringComparison.Ordinal) || item.Output.Contains("FormatError", StringComparison.Ordinal) ? "CheckFormat" : "Check";
        if (check == "CheckFormat" && table.Refusals.GetValueOrDefault(owner.FullName!) is { } refusal) check = "Check" + refusal;
        if (w.Text) sb.Append($"do __status = {call}; while (__text.Grow(__status)); FerroAbi.{check}(__status);");
        else sb.Append($"FerroAbi.{check}({call});");
        foreach (var s in w.After) sb.Append(' ').Append(s);
        if (last != null) sb.Append(' ').Append(last);
        var body = sb.Append(" }").ToString();
        // What goes by the elements there are sees all that .NET has set, and may run its handlers. What only reads a number does not.
        return (owner.Namespace == "Avalonia.Input" || owner.GetEvents(BindingFlags.Public | BindingFlags.Instance).Length > 0) && IsOwned(owner) && !_leaves.Contains(item.Function!) ? ElementBinder.Entered(body) : body;
    }

    /// <summary>What the next parameters of a function ask of an object, by the names of its properties: all of them, or for an own function those before
    /// one the object has no property for. An own function may ask what is in a value the object need not have, under both names: `vulkan_properties_layout`,
    /// what only one class of an interface has, which is null for the others, and an object of .NET for itself.</summary>
    private (string Name, Type Type, bool IsOut)[] Asked(Type t, string e, AbiValue[] rest, bool isOwn)
    {
        var asked = rest.Select(i => t.GetProperties().FirstOrDefault(o => AbiModel.Snake(o.Name) == i.Name) is { } own ? ($"{e}.{own.Name}", own.PropertyType, false) : isOwn ? Inside(t, e, i) : default).TakeWhile(static one => one.Item2 != null).ToArray();
        return isOwn || asked.Length == rest.Length ? asked : [];
    }

    /// <summary>Whether an own function takes one value of an object, which need not be there or is whether something is so, under the name of its property,
    /// and nothing for the object itself: `gl_profiles` of the options for a context.</summary>
    private static bool AsksOne(Type t, string name, AbiValue asks)
        => t.IsClass && AbiModel.Snake(name) != asks.Name && t.GetProperties().Any(p => AbiModel.Snake(p.Name) == asks.Name && (asks.Shape == "option<>" ? !p.PropertyType.IsValueType : asks.Shape == "bool" && p.PropertyType.FullName == "System.Boolean"));

    private (string Name, Type Type, bool IsOut) Inside(Type t, string e, AbiValue asks)
    {
        if (asks.Shape is AbiModel.Kept or AbiModel.Weak && asks.Name == AbiModel.Snake(e.TrimStart('@'))) return (e, t, false);
        if (asks.Shape == AbiModel.Kept && t.IsInterface && t.Assembly.GetTypes().Where(t.IsAssignableFrom).SelectMany(static of => of.GetProperties(BindingFlags.Public | BindingFlags.Instance | BindingFlags.DeclaredOnly))
            .Where(p => AbiModel.Snake(p.Name) == asks.Name).ToArray() is [{ } alone])
            return ($"({e} as {format(alone.DeclaringType!)})?.{alone.Name}", alone.PropertyType, false);
        foreach (var p in t.GetProperties())
            if (Nullable(p.PropertyType) is { } value && asks.Name.StartsWith(AbiModel.Snake(p.Name) + "_", StringComparison.Ordinal) && value.GetProperties().FirstOrDefault(o => AbiModel.Snake(p.Name) + "_" + AbiModel.Snake(o.Name) == asks.Name) is { } of)
                // What is not there is none, or the value of its type where the function does not ask whether it is.
                return asks.Shape != "option<>" ? ($"({e}.{p.Name}?.{of.Name} ?? default)", of.PropertyType, false)
                    : ($"({e}.{p.Name}?.{of.Name})", of.PropertyType.IsValueType && Nullable(of.PropertyType) == null ? p.PropertyType.GetGenericTypeDefinition().MakeGenericType(of.PropertyType) : of.PropertyType, false);
        return default;
    }

    private static bool IsEvent(Type t) { for (var of = t; of != null; of = of.BaseType) if (of.FullName == "Avalonia.Interactivity.RoutedEventArgs") return true; return false; }

    private static string Escape(string name) => name is "object" or "string" or "event" or "delegate" or "base" or "this" or "params" or "in" or "out" or "ref" or "new" or "default" or "operator" or "fixed" or "is" or "as" or "checked" or "lock" ? "@" + name : name;
    private static Type? Nullable(Type t) => t.IsConstructedGenericType && t.GetGenericTypeDefinition().FullName == "System.Nullable`1" ? t.GetGenericArguments()[0] : null;

    /// <summary>The format a provider of .NET has, or the one the application has for it; none, where FerroUI knows that of the platform.</summary>
    private static string Provided(string type, string provider)
        => $"{provider}?.GetFormat(typeof(global::{type})) as global::{type} ?? global::Avalonia.AvaloniaLocator.Current.GetService(typeof(global::{type})) as global::{type}";

    /// <summary>What a format (`formats`) says as a provider of formats: it provides itself, and the one for a provider is what that provides, else FerroUI's.</summary>
    private string? FormatOf(Type owner, MethodInfo m, (string Name, Type Type, bool IsOut)[] ps, string snake)
        => m.Name == "GetFormat" && ps is [{ Type.FullName: "System.Type" } asked] ? $"=> {Escape(asked.Name)} == typeof({format(owner)}) ? this : null;"
            : m.IsStatic && m.ReturnType == owner && ps is [{ Type.FullName: "System.IFormatProvider" } provider] && Bind(owner, [snake], true, ps, owner, []) is { } body ? $"{{ if (({Provided(owner.FullName!, Escape(provider.Name))}) is {{ }} provided) return provided;{body[1..]}" : null;

    private static readonly Dictionary<string, (string C, string Cs)> Numbers = new(StringComparer.Ordinal)
    {
        ["System.Double"] = ("double", "double"), ["System.Single"] = ("float", "float"), ["System.Int32"] = ("int32_t", "int"), ["System.UInt32"] = ("uint32_t", "uint"), ["System.Int64"] = ("int64_t", "long"),
        ["System.UInt64"] = ("uint64_t", "ulong"), ["System.IntPtr"] = ("intptr_t", "nint"), ["System.Byte"] = ("uint8_t", "byte"), ["System.SByte"] = ("int8_t", "sbyte"), ["System.Int16"] = ("int16_t", "short"), ["System.UInt16"] = ("uint16_t", "ushort"),
    };
    private static readonly Dictionary<string, string> Plain = Numbers.Values.ToDictionary(static v => v.C, static v => v.Cs, StringComparer.Ordinal);

    /// <summary>The struct of the library of this package that has an object of any class.</summary>
    private const string AnyValue = "ValueForm";

    private bool Fail(string why) { Why = why; return false; }

    /// <summary>Passes <paramref name="e"/> as the next parameters of the C function.</summary>
    private bool In(Writer w, Queue<AbiParameter> c, Type t, string shape, string e)
    {
        if (t.IsByRef)
        {
            if (c.Count == 0 || FormOf(t.GetElementType()!) is not (Form.Value, { } changed) || c.Peek().Type != changed.Struct + "*") return Fail("by reference");
            c.Dequeue();
            var place = w.Name(e);
            w.Fixed.Add($"fixed ({format(t.GetElementType()!)}* {place} = &{e})"); w.Arguments.Add(place);
            return true;
        }
        if (c.Count == 0) return Fail("too many parameters");
        var p = c.Dequeue();
        if (IsList(p, c)) return InList(w, p, c, t, e);
        // An object of any class: as a resource crosses, with its value where that is a number or a struct.
        if (p.Type == $"const {AnyValue}*" && !t.IsValueType)
        {
            var form = w.Name("form");
            w.Before.Add($"global::FerroUI.Avalonia.Interop.{AnyValue} {form}; global::Avalonia.Controls.NativeResources.Write({w.Keeper}, {e}, &{form});");
            w.Arguments.Add("&" + form);
            w.After.Insert(0, $"global::System.GC.KeepAlive({e});");
            return true;
        }
        if (p.Type == "bool" && p.Name.StartsWith("has_", StringComparison.Ordinal) && t.IsClass && OfDerived(t, p.Name["has_".Length..]) is { } derived)
        {
            // What only the objects of a class derived from it have: the quality of a picture as JPEG.
            w.Arguments.Add($"(byte)({e} is {format(derived.DeclaringType!)} ? 1 : 0)");
            (t, e) = (derived.PropertyType, $"({e} as {format(derived.DeclaringType!)})?.{derived.Name} ?? default");
            p = c.Dequeue();
        }
        else if (p.Type == "bool" && p.Name.StartsWith("has_", StringComparison.Ordinal) && shape.Contains("option<", StringComparison.Ordinal))
        {
            var inner = Nullable(t);
            w.Arguments.Add(inner != null ? $"(byte)({e}.HasValue ? 1 : 0)" : t.IsValueType ? "1" : $"(byte)({e} != null ? 1 : 0)");
            if (inner != null) { t = inner; e += ".GetValueOrDefault()"; }
            p = c.Dequeue();
            if (IsList(p, c)) return InList(w, p, c, t, $"({e} ?? [])");
        }
        else if (Nullable(t) != null && p.Type != "FerroHandle") return Fail("nullable in " + p.Type);
        if (p.Type == "const char*")
        {
            // What stands for an object is a text here, as the path of a folder or the name of an action.
            if (t.Namespace?.StartsWith("Avalonia", StringComparison.Ordinal) == true && table.Handles.TryGetValue(t.FullName ?? "", out var says)) { t = typeof(string); e = string.Format(System.Globalization.CultureInfo.InvariantCulture, says, e); }
            else if (t.FullName == "System.Uri") { t = typeof(string); e = shape.Contains("option<", StringComparison.Ordinal) ? e + "?.OriginalString" : $"FerroBound.NotNull({e}).OriginalString"; }
            else if (t.FullName == "System.Net.IPAddress") { t = typeof(string); e += ".ToString()"; }
            else if (t.IsConstructedGenericType && t.GetGenericArguments().All(static of => of.FullName == "System.String") && Parts(t, e) != null) { t = typeof(string); e = $"FerroBound.Joined({e})"; }
            // So is a row of texts, each of which ends with a NUL.
            else if (t.IsArray && t.GetElementType()!.FullName == "System.String") { t = typeof(string); e = $"string.Concat(global::System.Linq.Enumerable.Select({e} ?? [], static one => one + '\\0'))"; }
            // Options are their texts, as a service of a window is asked with them.
            else if (w.IsOwn && t is { IsClass: true, Namespace: ShimEmitter.Storage })
            {
                var said = w.Name("said");
                w.Before.Add($"var {said} = {ShimEmitter.Texts(t, e)};");
                (t, e) = (typeof(string), said);
            }
            // A culture is its language.
            else if (t.FullName == "System.Globalization.CultureInfo" && (w.IsOwn || shape.Contains("Locale", StringComparison.Ordinal))) { t = typeof(string); e = shape.Contains("option<", StringComparison.Ordinal) ? e + "?.Name" : $"FerroBound.NotNull({e}).Name"; }
            // A dictionary of the texts of an enumeration is one text: for each the number, a tab, the text and a NUL.
            else if (t.IsConstructedGenericType && t.GetGenericTypeDefinition().FullName == "System.Collections.Generic.IReadOnlyDictionary`2" && t.GenericTypeArguments is [{ IsEnum: true } by, { FullName: "System.String" }] && Same(by))
                { t = typeof(string); e = $"{e} is null ? null : string.Concat(global::System.Linq.Enumerable.Select({e}, static pair => $\"{{(int)pair.Key}}\\t{{pair.Value}}\\0\"))"; }
            // Values that are read from a text are one with commas between them.
            else if (ListOf(t) is { } values && values.Item.FullName != "System.Char" && values.Item.GetMethods().Any(static m => m is { IsStatic: true, Name: "Parse" } && m.GetParameters() is [{ ParameterType.FullName: "System.String" }]))
                { t = typeof(string); e = $"{e} is null ? null : string.Join(',', {e})"; }
            bool span = t.FullName?.StartsWith("System.ReadOnlySpan`1[[System.Char", StringComparison.Ordinal) == true;
            if (t.FullName != "System.String" && !span) return Fail($"text from {t.Name}");
            c.Dequeue();
            if (!span && !shape.Contains("option<", StringComparison.Ordinal)) w.Before.Add($"global::System.ArgumentNullException.ThrowIfNull({e});");
            var text = w.Name(e);
            w.Fixed.Add($"fixed (byte* {text} = FerroBound.Utf8({e}, stackalloc byte[256], out long {text}_length))");
            w.Arguments.Add(text); w.Arguments.Add(text + "_length");
            return true;
        }
        if (p.Type == AbiModel.Kept) { w.Arguments.Add($"global::FerroUI.Avalonia.Interop.FerroKnown.Keep({e})"); return true; }
        if (p.Type == AbiModel.Weak) { w.Arguments.Add($"(void*)(nint)global::System.Runtime.InteropServices.GCHandle.Alloc({e}, global::System.Runtime.InteropServices.GCHandleType.Weak)"); return true; }
        if (p.Type == "bool") { if (t.FullName != "System.Boolean") return Fail($"bool from {t.Name}"); w.Arguments.Add($"(byte)({e} ? 1 : 0)"); return true; }
        // A template of .NET is known by its handle, which is a number.
        if (p.Type == "int64_t" && w.IsOwn && t.FullName == "Avalonia.Controls.Templates.IDataTemplate")
        {
            w.Arguments.Add($"global::FerroUI.Avalonia.Interop.FerroElementBridge.TemplateId({e})");
            w.After.Insert(0, $"global::System.GC.KeepAlive({e});");
            return true;
        }
        if (Plain.TryGetValue(p.Type, out var number))
        {
            if (t.FullName == "System.TimeSpan") { if (!w.IsOwn && !shape.Contains("duration", StringComparison.Ordinal)) return Fail("time"); w.Arguments.Add($"{e}.Ticks / 10"); return true; }
            if (t.IsEnum) { if (Converted(t, e, true) is not { } member) return Fail($"members of {t.Name}"); w.Arguments.Add(member); return true; }
            if (t.FullName == "System.Char" && shape.EndsWith("char", StringComparison.Ordinal)) { w.Arguments.Add(e); return true; }
            if (!Numbers.TryGetValue(t.FullName ?? "", out var from)) return Fail($"{p.Type} from {t.Name}");
            w.Arguments.Add(from.Cs == number ? e : $"({number}){e}");
            return true;
        }
        if (p.Type == "FerroHandle") return Handle(w, t, shape, e);
        if (p.Type == "callback" && t.FullName == "System.Action" && c.Count > 1)
        {
            // A function of the application lives until FerroUI lets go of it.
            c.Dequeue(); c.Dequeue();
            string some = shape == "option<>" ? $"{e} is null ? null : " : "";
            w.Arguments.AddRange([some + "global::FerroUI.Avalonia.Interop.FerroEvent.Run", $"{some}(void*)global::System.Runtime.InteropServices.GCHandle.ToIntPtr(global::System.Runtime.InteropServices.GCHandle.Alloc({e}))", "global::FerroUI.Avalonia.Interop.FerroEvent.Released"]);
            return true;
        }
        var plain = p.Type.Replace("const ", "").TrimEnd('*');
        if (model.Structs.ContainsKey(plain))
        {
            // A struct of one number is the number: FontWeight(i32) for FontWeight.
            if (t.IsEnum && OneNumber(plain) is { } single)
            {
                if (p.Type == plain) { w.Arguments.Add($"({single}){e}"); return true; }
                var held = w.Name(e);
                w.Before.Add($"var {held} = ({single}){e};"); w.Arguments.Add("&" + held);
                return true;
            }
            if (IsTurned(plain, t))
            {
                if (p.Type == plain) { w.Arguments.Add($"new FerroAbi.{plain}({e})"); return true; }
                var turned = w.Name(e);
                w.Before.Add($"var {turned} = new FerroAbi.{plain}({e});"); w.Arguments.Add("&" + turned);
                return true;
            }
            if (FormOf(t) is (Form.Inline, { } inline) && inline.Struct == plain && HasLayout(t))
            {
                if (p.Type != plain && !p.Type.StartsWith("const ", StringComparison.Ordinal)) return Fail("an inline struct that changes");
                var held = w.Name(e);
                w.Before.Add($"var {held} = FerroBound.NotNull({e})._held;"); w.Arguments.Add((p.Type == plain ? "" : "&") + held);
                return true;
            }
            if (!IsNumerics(t, plain) && (FormOf(t) is not (Form.Value, { } value) || value.Struct != plain)) return Fail($"{plain} from {t.Name}");
            if (p.Type == plain) { w.Arguments.Add(e); return true; }
            var copy = w.Name(e.Split('.')[0]);
            w.Before.Add($"var {copy} = {e};"); w.Arguments.Add("&" + copy);
            return true;
        }
        return Fail($"{p.Type} ({Short(shape)})");
    }

    /// <summary>The property of this name that one class derived from an abstract one has.</summary>
    private static PropertyInfo? OfDerived(Type t, string name)
        => !t.IsAbstract ? null : t.Assembly.GetTypes().Where(d => d.BaseType == t).SelectMany(static d => d.GetProperties(BindingFlags.Public | BindingFlags.Instance | BindingFlags.DeclaredOnly)).Where(p => AbiModel.Snake(p.Name) == name).ToArray() is [var only] ? only : null;

    private bool Handle(Writer w, Type t, string shape, string e)
    {
        bool optional = shape.Contains("option<", StringComparison.Ordinal);
        if (table.Handles.TryGetValue((Nullable(t) ?? t).FullName ?? "", out var found))
        {
            var known = string.Format(System.Globalization.CultureInfo.InvariantCulture, found, e);
            w.Arguments.Add(w.Before.Contains(Flush) ? Sent(w, known) : known);
            if (found.Contains("FerroBound.HandleOf(", StringComparison.Ordinal)) w.After.Insert(0, $"global::System.GC.KeepAlive({e});");
            return true;
        }
        if (Temporary(w, Nullable(t) ?? t, e, Nullable(t) != null || optional)) return true;
        if (t.FullName == "System.IFormatProvider" && table.Formats.FirstOrDefault(name => shape.Contains("::" + name[(name.LastIndexOf('.') + 1)..], StringComparison.Ordinal)) is { } wanted)
        {
            var provided = w.Name(e);
            w.Before.Add($"var {provided} = {Provided(wanted, e)};"); w.Arguments.Add($"({provided}?.FerroHandle ?? 0)");
            w.After.Insert(0, $"global::System.GC.KeepAlive({provided});");
            return true;
        }
        if (t.FullName is "System.IFormatProvider" or "System.Globalization.CultureInfo" && (shape is AbiModel.AnyObject or "option<>" || shape.Contains("CultureInfo", StringComparison.Ordinal)))
        {
            w.Arguments.Add($"FerroCulture.Of({e})");
            return true;
        }
        if (t.FullName == "System.Object" && w.OfElement && shape.Contains("ref:ferroui_base::FerroObject", StringComparison.Ordinal))
        {
            // An element takes an object of the property system here. Another one is refused by the cast, as it is by the official packages.
            w.Arguments.Add(Sent(w, $"((global::Avalonia.AvaloniaObject?){e})?.FerroHandle ?? 0"));
            w.After.Insert(0, $"global::System.GC.KeepAlive({e});");
            return true;
        }
        if (t.FullName == "System.Object" || shape.Contains("AnyValue", StringComparison.Ordinal))
        {
            return Fail("object has no handle yet");
#pragma warning disable CS0162
            var any = w.Name("any");
            w.Before.Add($"using var {any} = FerroValue.Of({e});"); w.Arguments.Add(any + ".Handle");
            return true;
        }
        var (form, type) = FormOf(Nullable(t) ?? t);
        if (shape != AbiModel.AnyObject && shape != "option<>" && !shape.Contains("::" + type?.Name, StringComparison.Ordinal)) return Fail($"{Short(shape)} from {t.Name}");
        switch (form)
        {
            case Form.Owned when !IsOwned(Nullable(t) ?? t): return Fail($"{t.Name} has no handle yet");
            case Form.Interface when table.Backed.ContainsKey(t.FullName!):
                // One FerroUI has the objects of, which their class owns.
                w.Arguments.Add(optional ? $"({e} is null ? 0 : FerroBound.HandleOf({e}))" : $"FerroBound.HandleOf({e})");
                w.After.Insert(0, $"global::System.GC.KeepAlive({e});");
                return true;
            case Form.Interface: return Fail($"{t.Name} has no handle yet");
            case Form.Owned:
                w.Arguments.Add(Nullable(t) != null ? $"({e}?.FerroHandle ?? 0)" : !t.IsValueType ? optional ? $"({e}?.FerroHandle ?? 0)" : $"FerroBound.NotNull({e}).FerroHandle" : $"{e}.FerroHandle");
                // The finalizer releases the handle on a thread of its own.
                w.After.Insert(0, t.IsValueType ? $"global::System.GC.KeepAlive({e}{(Nullable(t) != null ? "?" : "")}._ferro);" : $"global::System.GC.KeepAlive({e});");
                return true;
            case Form.Element:
                w.Arguments.Add(Sent(w, Nullable(t) != null || (optional || shape == AbiModel.AnyObject) && !t.IsValueType ? $"{e}?.FerroHandle ?? 0" : $"{e}.FerroHandle"));
                w.After.Insert(0, $"global::System.GC.KeepAlive({e});");
                return true;
            default: return Fail($"{Short(shape)} from {t.Name}");
        }
    }

    private const string Flush = "global::FerroUI.Avalonia.Interop.FerroChanges.TakeIfPending();";

    /// <summary>FerroUI has to have what .NET has set so far before it looks at an object. An object may be made when its handle is
    /// asked for, so the handles come first.</summary>
    private static string Sent(Writer w, string handle)
    {
        var name = "__object" + w.Before.Count;
        w.Before.Remove(Flush);
        w.Before.Add($"ulong {name} = {handle};");
        w.Before.Add(Flush);
        return name;
    }

    /// <summary>What makes a list or a dictionary of one text, which has a zero between its parts: those of a record in a list are the parameters of
    /// its constructor. Those of an array have a zero after them, as they have on the way to FerroUI.</summary>
    private string? Parts(Type t, string text)
    {
        if (t.IsArray && t.GetElementType()!.FullName == "System.String") return $"{text}.Split('\\0')[..^1]";
        if (!t.IsConstructedGenericType) return null;
        const string Linq = "global::System.Linq.Enumerable.";
        var (of, split) = (t.GetGenericArguments(), $"FerroBound.Split({text})");
        switch (t.GetGenericTypeDefinition().FullName)
        {
            case "System.Collections.Generic.Dictionary`2" when of.All(static one => one.FullName == "System.String"): return $"FerroBound.Pairs({text})";
            case "System.Collections.Generic.IReadOnlyDictionary`2" when Part(of[0], "one[0]") is { } key && Part(of[1], "one[1]") is { } value:
                return $"{Linq}ToDictionary({Linq}Chunk({split}, 2), static one => {key}, static one => {value})";
            case "System.Collections.Generic.IReadOnlyList`1" or "System.ReadOnlySpan`1":
                if (of[0].FullName == "System.String") return split;
                var made = of[0].GetConstructors(BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance).Select(static c => c.GetParameters()).MaxBy(static ps => ps.Length) ?? [];
                var parts = made.Select((p, i) => Part(p.ParameterType, $"one[{i}]")).ToArray();
                return parts.Length < 2 || parts.Contains(null) ? null : $"{Linq}ToArray({Linq}Select({Linq}Chunk({split}, {parts.Length}), static one => new {format(of[0])}({string.Join(", ", parts)})))";
            default: return null;
        }
    }

    /// <summary>A value from its text: the pairs of a dictionary are <c>key=value</c> with commas between.</summary>
    private string? Part(Type t, string text)
    {
        const string Linq = "global::System.Linq.Enumerable.", Globalization = "global::System.Globalization.CultureInfo.";
        if (Nullable(t) is { } inner) return Part(inner, text) is { } value ? $"{text}.Length == 0 ? null : {value}" : null;
        if (t.FullName is "System.String") return text;
        if (t.FullName is "System.Boolean") return $"{text} == \"1\"";
        if (t.FullName is "System.Globalization.CultureInfo") return $"{Globalization}GetCultureInfo({text})";
        if (t.IsPrimitive) return $"{format(t)}.Parse({text}, {Globalization}InvariantCulture)";
        if (t.GetMethods().Any(static m => m is { IsStatic: true, Name: "Parse" } && m.GetParameters() is [{ ParameterType.FullName: "System.String" }])) return $"{format(t)}.Parse({text})";
        return t.IsConstructedGenericType && t.GetGenericTypeDefinition().FullName == "System.Collections.Generic.IReadOnlyDictionary`2" && Part(t.GetGenericArguments()[0], "at[0]") is { } key && Part(t.GetGenericArguments()[1], "at[1]") is { } of
            ? $"{Linq}ToDictionary({Linq}Select({text}.Split(',', global::System.StringSplitOptions.RemoveEmptyEntries), static at => at.Split('=')), static at => {key}, static at => {of})" : null;
    }

    /// <summary>A class that is nothing but its values is made of them: FerroUI gives each under the name its constructor has for it. That of an
    /// interface is the one with its name.</summary>
    private string? OutParts(Writer w, Queue<AbiParameter> c, Type t)
    {
        // A text is a place, its size and its length.
        var names = c.Where((p, i) => p.Name != "present" && !(i > 0 && c.ElementAt(i - 1).Type == "char*") && !(i > 1 && c.ElementAt(i - 2).Type == "char*")).Select(static p => p.Name).ToArray();
        var asked = t;
        // Several values without a name are given one after the other.
        if (t.FullName?.StartsWith("System.ValueTuple`", StringComparison.Ordinal) == true && t.GetGenericArguments() is var each && each.Length == names.Length)
            return each.Select(one => Out(w, c, one, "present")).ToArray() is var some && some.Contains(null) ? null : $"({string.Join(", ", some)})";
        if (t.IsInterface && names.Length > 1) t = t.Assembly.GetType($"{t.Namespace}.{t.Name[1..]}") ?? t;
        if (names.Length < 2 || t.GetConstructors().FirstOrDefault(one => one.GetParameters().Select(static p => AbiModel.Snake(p.Name ?? "")).SequenceEqual(names)) is not { } made) return null;
        var values = made.GetParameters().Select(p => Out(w, c, Nullable(p.ParameterType) ?? p.ParameterType, "present")).ToArray();
        if (values.Contains(null)) return null;
        var value = $"new {format(t)}({string.Join(", ", values)})";
        if (c.Count == 0) return value;
        c.Dequeue(); w.Before.Add("byte __present;"); w.Arguments.Add("&__present");
        return $"__present != 0 ? {value} : {(asked == t ? $"new {format(t)}()" : "null!")}";
    }

    /// <summary>Takes the result of the C function: the expression of it in C#.</summary>
    private string? Out(Writer w, Queue<AbiParameter> c, Type t, string? present)
    {
        if (c.Count == 0) return No("returns nothing");
        var p = c.Dequeue();
        if (c.Count > 1 && c.Peek() is { Name: "capacity", Type: "int64_t" } && p.Type != "char*")
        {
            // A list that is not there is none, and not one without items.
            var all = OutList(w, p, c, t);
            if (all == null || c.Count == 0 || c.Peek().Name != (present ?? "present")) return all;
            if (present == null) { c.Dequeue(); w.Before.Add("byte __present = 1;"); w.Arguments.Add("&__present"); }
            return $"__present != 0 ? {all} : default({format(t)})";
        }
        if (p.Type == "char*")
        {
            var text = t.FullName switch { "System.String" => "__text.TakeText()", "System.Uri" => "new global::System.Uri(__text.TakeText(), global::System.UriKind.RelativeOrAbsolute)", _ => Parts(t, "__text.TakeText()") };
            if (text == null || w.Text) return No($"{t.Name} from text");
            c.Dequeue(); c.Dequeue();
            w.Text = true;
            w.Before.Add("byte* __room = stackalloc byte[256]; var __text = new FerroBound.List<byte>(__room, 256);");
            w.Arguments.Add("__text.Room"); w.Arguments.Add("__text.Size"); w.Arguments.Add("__text.Count");
            if (present != null || c.Count == 0 || c.Peek().Name != "present") return text;
            c.Dequeue(); w.Before.Add("byte __present = 1;"); w.Arguments.Add("&__present");
            return $"__present == 0 ? null! : {text}";
        }
        if (p.Type == "FerroSlice*" && w.IsOwn)
        {
            // Bytes that .NET gets in one call, as what it has for them.
            var bytes = w.Name(p.Name);
            if ((t.FullName == "System.IO.Stream" ? $"new global::System.IO.MemoryStream({bytes}.Take<byte>(), false)" : ListOf(t) is { Item.FullName: "System.Byte" } ? $"{bytes}.Take<byte>()" : null) is not { } read) return No($"{t.Name} from bytes");
            w.Before.Add($"global::FerroUI.Avalonia.Interop.FerroSlice {bytes};");
            w.Arguments.Add("&" + bytes);
            return present == null ? read : $"__present != 0 ? {read} : default";
        }
        bool optional = present == null && c.Count > 0 && c.Peek().Name == "present";
        var inner = Nullable(t);
        string? value = null;
        var type = p.Type.EndsWith('*') ? p.Type[..^1] : null;
        if (type == null) return No("returns " + p.Type);
        var want = inner ?? t;
        var held = w.Results++ == 0 ? "__result" : $"__result{w.Results}";
        // Where nobody has set a property yet, it gets a new one.
        if (type == AbiModel.Kept) { w.Before.Add($"void* {held};"); value = $"global::FerroUI.Avalonia.Interop.FerroKnown.Kept<{format(want)}>({held}){(_settable == null ? "!" : $" ?? ({_settable} = new())")}"; }
        else if (type == AnyValue && !want.IsValueType)
        {
            w.Before.Add($"global::FerroUI.Avalonia.Interop.{AnyValue} {held};");
            value = $"({format(want)})global::Avalonia.Controls.NativeResources.Read(&{held})";
        }
        else if (OneNumber(type) is { } single && want.IsEnum) { w.Before.Add($"{single} {held};"); value = $"({format(want)}){held}"; }
        else if (type == "bool") { if (want.FullName != "System.Boolean") return No($"{t.Name} from bool"); w.Before.Add($"byte {held};"); value = $"{held} != 0"; }
        else if (Plain.TryGetValue(type, out var number))
        {
            w.Before.Add($"{number} {held};");
            if (Made(want, held) is { } token) value = token;
            else if (want.FullName == "System.TimeSpan") value = $"new global::System.TimeSpan({held} * 10)";
            else if (want.FullName == "System.DateTimeOffset") value = $"new global::System.DateTimeOffset({held}, default)";
            else if (want.FullName == "System.Char") value = $"(char){held}";
            else if (want.FullName == "System.IntPtr" && number == "ulong") value = $"(nint){held}";
            else if (want.IsEnum) { if ((Converted(want, held, false) ?? (w.IsOwn ? $"({format(want)}){held}" : null)) is not { } member) return No($"members of {want.Name}"); value = member; }
            else if (Numbers.TryGetValue(want.FullName ?? "", out var to)) value = to.Cs == number ? held : $"({to.Cs}){held}";
            else return No($"{t.Name} from {type}");
        }
        else if (type == "FerroHandle")
        {
            w.Before.Add($"ulong {held};");
            if (Made(want, held) is { } made) value = made;
            // What an own function gives to be ended: the object ends when its handle is released.
            else if (w.IsOwn && want.FullName == "System.IDisposable") value = $"new FerroBound.Temporary({held}, null)";
            else if (want.FullName == "System.Object") return No("object has no handle yet");
            else if (FormOf(want).Form == Form.Element) value = string.Format(System.Globalization.CultureInfo.InvariantCulture, Taken(want), held);
            else if (FormOf(want).Form is Form.Owned or Form.Interface) return No($"{want.Name} has no handle yet");
            else return No($"{t.Name} from a handle");
            if (inner != null) value = $"({held} == 0 ? null : {value})";
        }
        else if (IsTurned(type, want)) { w.Before.Add($"FerroAbi.{type} {held};"); value = held + ".Value"; }
        else if (IsNumerics(want, type)) { w.Before.Add($"{format(want)} {held};"); value = held; }
        else if (model.Structs.ContainsKey(type))
        {
            if (FormOf(want) is not (Form.Value or Form.Inline, { } found) || found.Struct != type || found.Struct != null && FormOf(want).Form == Form.Inline && !HasLayout(want)) return No($"{t.Name} from {type}");
            w.Before.Add($"{LayoutOf(want)} {held};"); value = FormOf(want).Form == Form.Inline ? $"new {format(want)}({held})" : held;
        }
        else return No($"{t.Name} from {p.Type}");
        w.Arguments.Add("&" + held);
        if (optional)
        {
            c.Dequeue(); w.Before.Add("byte __present;"); w.Arguments.Add("&__present");
            // No place in a list is -1.
            value = inner != null ? $"__present != 0 ? {value} : null" : want.FullName == "System.Int32" ? $"__present != 0 ? {value} : -1" : want.IsValueType ? $"__present != 0 ? {value} : default" : $"__present != 0 ? {value} : null!";
        }
        return value;
    }

    /// <summary>Whether a type of the runtime lies in memory as the struct of C: both have the numbers of a vector or a matrix in a row.</summary>
    private static bool IsNumerics(Type t, string c) => t.Namespace == "System.Numerics" && c == "FerroBase" + t.Name;

    /// <summary>The number a struct of one number is.</summary>
    private string? OneNumber(string c) => model.Structs.TryGetValue(c, out var fields) && fields is [var only] && Plain.TryGetValue(only.Type, out var number) ? number : null;

    /// <summary>The values FerroUI has for the members of an enumeration, by their names; null when it does not have all of them.</summary>
    private Dictionary<string, long>? ValuesOf(Type t) => FormOf(t) is (Form.Enum, { } type) ? ValuesOf(t, type) : null;

    private static Dictionary<string, long>? ValuesOf(Type t, AbiType type)
    {
        var theirs = type.Variants.DistinctBy(static v => Plainly(v.Name)).ToDictionary(static v => Plainly(v.Name), static v => v.Value, StringComparer.OrdinalIgnoreCase);
        var values = new Dictionary<string, long>(StringComparer.Ordinal);
        var ours = t.GetFields(BindingFlags.Public | BindingFlags.Static);
        foreach (var f in ours)
        {
            // Another name of a member FerroUI has.
            if (!theirs.ContainsKey(f.Name) && ours.FirstOrDefault(o => ValueOf(o) == ValueOf(f) && theirs.ContainsKey(o.Name)) is { } same) { values[f.Name] = theirs[same.Name]; continue; }
            // No flag is no member of a set of flags.
            if (theirs.TryGetValue(f.Name, out var value) || f.Name == "None" && t.GetCustomAttributesData().Any(static a => a.AttributeType.Name == "FlagsAttribute")) values[f.Name] = value;
            else return null;
        }
        return values;
    }

    /// <summary>Whether the members of an enumeration have the same values in FerroUI, which has one of the name for some of the runtime, as the days of a week.</summary>
    public bool Same(Type t)
        => (ValuesOf(t) ?? (t.IsEnum && t.Namespace?.StartsWith("System", StringComparison.Ordinal) == true && model.TypesByName.GetValueOrDefault(t.Name)?.Find(static one => one.Variants.Length > 0) is { } own ? ValuesOf(t, own) : null)) is { } values && t.GetFields(BindingFlags.Public | BindingFlags.Static).All(f => values[f.Name] == ValueOf(f));

    private static string Plainly(string name) => name.Replace("_", "", StringComparison.Ordinal);
    private static long ValueOf(FieldInfo f) => Convert.ToInt64(f.GetRawConstantValue(), System.Globalization.CultureInfo.InvariantCulture);

    /// <summary>A member of an enumeration as the number FerroUI has for it, or the other way; null when FerroUI does not have all of them.</summary>
    private string? Converted(Type t, string e, bool toFerro)
    {
        if (ValuesOf(t) is not { } theirs) return null;
        var ours = t.GetFields(BindingFlags.Public | BindingFlags.Static);
        if (ours.All(f => theirs[f.Name] == ValueOf(f))) return toFerro ? $"(int){e}" : $"({format(t)}){e}";
        if (t.GetCustomAttributesData().Any(static a => a.AttributeType.Name == "FlagsAttribute")) return null;
        return $"({e} switch {{ {string.Join(", ", ours.DistinctBy(ValueOf).Select(f => toFerro ? $"{format(t)}.{f.Name} => {theirs[f.Name]}" : $"{theirs[f.Name]} => {format(t)}.{f.Name}"))}, _ => default }})";
    }

    private static string Short(string shape) => System.Text.RegularExpressions.Regex.Replace(shape, @"ferroui_\w+(::\w+)*::", "");
}
