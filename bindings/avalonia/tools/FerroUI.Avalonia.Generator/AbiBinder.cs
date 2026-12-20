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
    Enum,
}

/// <summary>Writes the bodies of the public API as calls of the C ABI. A member is bound when FerroUI has one of its name whose
/// parameters all have a form; the C declaration decides what is passed.</summary>
internal sealed class AbiBinder(AbiModel model, Func<Type, string> format, BindTable table)
{
    private readonly Dictionary<Type, (Form Form, AbiType? Type)> _forms = [];
    /// <summary>Types whose .NET side is generated with a handle.</summary>
    public HashSet<string> WithHandle { get; } = new(StringComparer.Ordinal);
    /// <summary>The members of bound types that have no call, and why.</summary>
    public List<string> Unbound { get; } = [];

    public SortedSet<string> Used { get; } = new(StringComparer.Ordinal);
    private readonly Dictionary<string, Type> _structs = new(StringComparer.Ordinal);
    public string Why { get; private set; } = "";

    /// <summary>Types whose name in FerroUI is another one.</summary>
    private static readonly Dictionary<string, string> Renamed = new(StringComparer.Ordinal)
    {
        ["Avalonia.AvaloniaObject"] = "FerroObject", ["Avalonia.AvaloniaProperty"] = "FerroProperty", ["Avalonia.Collections.AvaloniaList`1"] = "FerroList",
        ["Avalonia.Markup.Xaml.XamlIl.Runtime.IAvaloniaXamlIlParentStackProvider"] = "IFerroXamlIlParentStackProvider",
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
        if (t.IsInterface) return type.Kind == "trait" ? (Form.Interface, type) : (Form.None, type);
        if (type.Struct != null) return t.IsValueType ? (Form.Value, type) : (Form.None, type);
        if (element) return type.Kind == "class" || type.Name == "FerroObject" ? (Form.Element, type) : (Form.None, type);
        if (type.Kind == "class") return (Form.Owned, type);
        return type.Kind is "struct" or "trait" && type.Handle != null || type.Kind == "enum" ? (Form.Owned, type) : (Form.None, type);
    }

    private static bool IsElement(Type t)
    {
        for (var b = t; b != null; b = b.BaseType) if (b.FullName == "Avalonia.AvaloniaObject") return true;
        return false;
    }

    // ---- Members -----------------------------------------------------------------------------------------------------------

    public string? Getter(Type owner, PropertyInfo p)
    {
        var snake = AbiModel.Snake(p.Name);
        var (form, type) = FormOf(owner);
        if (form == Form.Value && !p.GetMethod!.IsStatic && model.Structs.TryGetValue(type!.Struct!, out var fields) && fields.Any(f => f.Name == snake)) return $"=> {FieldName(snake)};";
        return Bind(owner, [snake, "is_" + snake, "get_" + snake, snake + "_value"], p.GetMethod!.IsStatic, [], p.PropertyType, []);
    }

    public string? Setter(Type owner, PropertyInfo p)
        => Field(owner, AbiModel.Snake(p.Name)) is { } field && !p.SetMethod!.IsStatic ? $"=> {field.Name} = value;" : Bind(owner, ["set_" + AbiModel.Snake(p.Name)], p.SetMethod!.IsStatic, [("value", p.PropertyType, false)], null, []);

    /// <summary>The fields of a struct with the C layout, in its order, with the types they have in C#.</summary>
    public IEnumerable<(string Name, string Type, string Snake)> Fields(Type owner)
    {
        if (FormOf(owner) is not (Form.Value, { } type)) yield break;
        foreach (var (c, snake) in model.Structs[type.Struct!])
        {
            var property = owner.GetProperties(BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance).Select(static p => new { p.Name, p.PropertyType })
                .Concat(owner.GetFields(BindingFlags.Public | BindingFlags.Instance).Select(static f => new { f.Name, PropertyType = f.FieldType })).FirstOrDefault(p => AbiModel.Snake(p.Name) == snake);
            var cs = c == "bool" ? "bool" : property is { PropertyType: { IsEnum: true } e } ? format(e) : Plain.TryGetValue(c, out var number) ? number
                : model.TypesByName.Values.SelectMany(static a => a).FirstOrDefault(a => a.Struct == c) is { } inner && property != null && FormOf(property.PropertyType).Type == inner ? format(property.PropertyType) : null;
            yield return (PublicField(owner, snake)?.Name ?? FieldName(snake), cs ?? "", snake);
        }
    }

    /// <summary>The field the public API itself has for a value.</summary>
    public static FieldInfo? PublicField(Type owner, string snake) => owner.GetFields(BindingFlags.Public | BindingFlags.Instance).FirstOrDefault(f => AbiModel.Snake(f.Name) == snake);

    private (string Name, string Type, string Snake)? Field(Type owner, string snake)
        => Fields(owner).FirstOrDefault(f => f.Snake == snake) is { Name: not null } field ? field : null;

    /// <summary>Whether a struct can be declared with the C layout: each of its fields has a type in C#.</summary>
    public bool HasLayout(Type owner)
    {
        if (FormOf(owner) is not (Form.Value, { } type) || Fields(owner).ToArray() is not { Length: > 0 } fields || fields.Any(static f => f.Type.Length == 0)) return false;
        _structs[type.Struct!] = owner;
        return true;
    }

    /// <summary>The class an assembly calls the C functions through: a method for each, over the table of the library.</summary>
    public string EmitFunctions(string space, IReadOnlyCollection<string> used, IReadOnlyList<string> table, ulong fingerprint)
    {
        var sb = new StringBuilder();
        sb.AppendLine("// <auto-generated>").AppendLine("// Generated by FerroUI.Avalonia.Generator from the headers of the C ABI.").AppendLine("// </auto-generated>");
        sb.AppendLine("#pragma warning disable").AppendLine($"namespace {space}").AppendLine("{").AppendLine("    using FerroUI.Avalonia.Interop;").AppendLine("    internal static unsafe class FerroAbi").AppendLine("    {");
        sb.AppendLine($"        private static readonly nint* s_table = FerroBound.Table({fingerprint}UL);");
        sb.AppendLine("        internal static void Check(int status) { if (status != 0) FerroBound.Throw(status); }");
        sb.AppendLine("        internal static void CheckFormat(int status) { if (status != 0) FerroBound.ThrowFormat(status); }");
        foreach (var name in used)
        {
            var ps = model.Functions[name];
            var types = ps.Select(p => CsType(p.Type)).ToArray();
            var names = ps.Select(static p => Escape(p.Name)).ToArray();
            // A function of numbers and structs alone calls nobody: the collector need not know.
            var convention = ps.All(p => p.Type is not ("FerroHandle" or "FerroHandle*" or "const char*" or "char*" or "callback")) ? "Cdecl, SuppressGCTransition" : "Cdecl";
            sb.AppendLine($"        internal static int {name}({string.Join(", ", types.Zip(names, static (t, n) => $"{t} {n}"))}) => ((delegate* unmanaged[{convention}]<{string.Concat(types.Select(static t => t + ", "))}int>)s_table[{Index(table, name)}])({string.Join(", ", names)});");
        }
        return sb.AppendLine("    }").AppendLine("}").ToString();
    }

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
        var type = bare switch { "FerroHandle" => "ulong", "char" or "bool" => "byte", _ => Plain.GetValueOrDefault(bare) };
        if (type != null) return pointer ? type + "*" : type;
        return pointer ? "void*" : _structs.TryGetValue(bare, out var known) ? format(known) : throw new InvalidOperationException($"{c} has no type in C#");
    }

    /// <summary>The table of the library: the functions the generated code calls, in the same order.</summary>
    public string EmitTable(IReadOnlyList<string> table, ulong fingerprint)
    {
        var sb = new StringBuilder();
        sb.AppendLine("//! The functions of the C ABI that the generated code of FerroUI.Avalonia calls, in its order.").AppendLine("//! Generated by FerroUI.Avalonia.Generator; do not edit.").AppendLine();
        sb.AppendLine("/// The address of a function.").AppendLine("#[repr(transparent)]").AppendLine("pub struct Bound(*const ());").AppendLine();
        sb.AppendLine("// SAFETY: the addresses of functions, which are the same on every thread.").AppendLine("unsafe impl Sync for Bound {}").AppendLine();
        sb.AppendLine($"static TABLE: [Bound; {table.Count}] = [");
        foreach (var name in table) sb.AppendLine($"    Bound({model.CrateOf[name]}::{name} as *const ()),");
        sb.AppendLine("];").AppendLine();
        sb.AppendLine("/// The table, or NULL for code generated for another one.").AppendLine("#[no_mangle]").AppendLine("pub extern \"C\" fn ferro_avalonia_bound(fingerprint: u64) -> *const Bound {");
        sb.AppendLine($"    if fingerprint == {fingerprint} {{").AppendLine("        TABLE.as_ptr()").AppendLine("    } else {").AppendLine("        std::ptr::null()").AppendLine("    }").AppendLine("}");
        return sb.ToString();
    }

    /// <summary>A number that differs when the functions, or what they take, do.</summary>
    public ulong Fingerprint(IReadOnlyList<string> table)
    {
        ulong hash = 14695981039346656037;
        foreach (var c in string.Join(";", table.Select(n => n + "(" + string.Join(",", model.Functions[n].Select(static p => p.Type)) + ")"))) hash = (hash ^ c) * 1099511628211;
        return hash;
    }

    /// <summary>A member as the table names it: <c>Avalonia.Media.Color.ToHsl(Byte,Byte,Byte,Byte)</c>.</summary>
    public static string KeyOf(Type owner, string name, ParameterInfo[] parameters) => $"{owner.FullName}.{name}({string.Join(",", parameters.Select(static p => p.ParameterType.Name))})";

    /// <summary>The type a parameter passes: <c>in</c> takes a value as well.</summary>
    private static Type Passed(ParameterInfo p) => p.ParameterType.IsByRef && p.IsIn && !p.IsOut ? p.ParameterType.GetElementType()! : p.ParameterType;

    public string? Method(Type owner, MethodInfo m)
    {
        if (m.IsGenericMethod) return No("generic method");
        var key = KeyOf(owner, m.Name, m.GetParameters());
        if (table.Net.TryGetValue(key, out var net)) return net;
        var snake = table.Members.GetValueOrDefault(key) ?? AbiModel.Snake(m.Name);
        if (m.Name == "Deconstruct" && m.GetParameters() is { Length: > 1 } parts && parts.All(p => p.IsOut && owner.GetProperties().Any(o => o.Name.Equals(p.Name, StringComparison.OrdinalIgnoreCase))))
            return "{ " + string.Join(" ", parts.Select(p => $"{Escape(p.Name!)} = this.{owner.GetProperties().First(o => o.Name.Equals(p.Name, StringComparison.OrdinalIgnoreCase)).Name};")) + " }";
        var ps = m.GetParameters().Select(static p => (p.Name!, ParameterType: Passed(p), p.IsOut)).ToArray();
        var returns = m.ReturnType.FullName == "System.Void" ? null : m.ReturnType;
        if (Bind(owner, [snake], m.IsStatic, ps, returns, ["_"]) is { } body) return body;
        // A static method that takes the instance: the original has both forms of some.
        var why = Why;
        if (m.IsStatic && ps.Length > 0 && ps[0].ParameterType == owner && !ps[0].IsOut
            && owner.GetMethods().FirstOrDefault(o => !o.IsStatic && !o.IsGenericMethod && o.Name == m.Name && o.GetParameters().Select(static p => p.ParameterType).SequenceEqual(ps.Skip(1).Select(static p => p.ParameterType))) is { })
            return $"=> {Escape(ps[0].Item1)}.{m.Name}({string.Join(", ", ps.Skip(1).Select(static p => Escape(p.Item1)))});";
        return No(why);
    }

    public string? Constructor(Type owner, ConstructorInfo c)
    {
        var ps = c.GetParameters();
        var key = KeyOf(owner, "new", ps);
        if (table.Net.TryGetValue(key, out var net)) return net;
        // What only sets the fields is no call.
        if (HasLayout(owner) && Fields(owner).ToArray() is var fields && ps.Length == fields.Length && ps.All(p => fields.Any(f => f.Snake == AbiModel.Snake(p.Name!) && f.Type == format(p.ParameterType))))
            return "{ " + string.Join(" ", ps.Select(p => $"this.{fields.First(f => f.Snake == AbiModel.Snake(p.Name!)).Name} = {Escape(p.Name!)};")) + " }";
        return Bind(owner, [table.Members.GetValueOrDefault(key) ?? "new"], true, ps.Select(static p => (p.Name!, Passed(p), p.IsOut)).ToArray(), owner, [""], isConstructor: true);
    }

    private static readonly Dictionary<string, string> Operators = new(StringComparer.Ordinal)
    {
        ["op_Addition"] = "add", ["op_Subtraction"] = "sub", ["op_Multiply"] = "mul", ["op_Division"] = "div", ["op_Modulus"] = "rem", ["op_UnaryNegation"] = "neg",
    };

    /// <summary>An operator: one of FerroUI with its operands, or the same with the operands the other way round.</summary>
    public string? Operator(Type owner, MethodInfo m)
    {
        var ps = m.GetParameters();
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

    private static readonly Dictionary<string, string> RustNumbers = new(StringComparer.Ordinal) { ["double"] = "f64", ["float"] = "f32", ["int"] = "i32", ["uint"] = "u32", ["long"] = "i64", ["byte"] = "u8" };

    /// <summary>A conversion between structs of the same numbers.</summary>
    public string? Conversion(Type owner, MethodInfo m)
    {
        var from = m.GetParameters()[0];
        if (HasLayout(from.ParameterType) && HasLayout(m.ReturnType) && Fields(from.ParameterType).Select(static f => f.Type).ToArray() is var given && m.ReturnType.GetConstructors().FirstOrDefault(c => c.GetParameters().Select(p => format(p.ParameterType)).SequenceEqual(given)) != null)
            return $"=> new({string.Join(", ", from.ParameterType.GetProperties().Where(p => Field(from.ParameterType, AbiModel.Snake(p.Name)) != null).OrderBy(p => Fields(from.ParameterType).Select(static f => f.Snake).ToList().IndexOf(AbiModel.Snake(p.Name))).Select(p => $"{Escape(from.Name!)}.{p.Name}"))});";
        return No("conversion");
    }

    /// <summary>What compares structs with the C layout: their fields.</summary>
    public string? Comparison(Type owner, MethodInfo m)
    {
        var ps = m.GetParameters();
        if (m.Name == "Equals" && ps is [var one]) return one.ParameterType == owner ? $"=> {string.Join(" && ", Fields(owner).Select(f => $"{f.Name} == {Escape(one.Name!)}.{f.Name}"))};"
            : one.ParameterType.FullName == "System.Object" ? $"=> {Escape(one.Name!)} is {format(owner)} other && Equals(other);" : null;
        if (m.Name != "GetHashCode" || ps.Length > 0) return null;
        var fields = Fields(owner).Select(static f => f.Name).ToArray();
        return fields.Length <= 8 ? $"=> global::System.HashCode.Combine({string.Join(", ", fields)});"
            : $"=> global::System.HashCode.Combine({string.Join(", ", fields.Take(7))}, global::System.HashCode.Combine({string.Join(", ", fields.Skip(7).Take(8))}));";
    }

    public static string FieldName(string snake) => "_" + snake;

    private string? No(string why) { Why = why; return null; }

    private string? Bind(Type owner, string[] names, bool isStatic, (string Name, Type Type, bool IsOut)[] parameters, Type? returns, string[] prefixes, bool isConstructor = false, string? self = null)
    {
        var (form, type) = FormOf(owner);
        if (form == Form.None) return No(type == null ? "no such type" : $"type is a {type.Kind}");
        var items = model.Members.GetValueOrDefault(type!.Path) ?? [];
        var all = items.Where(i => i.Function != null && (i.Receiver == null) == isStatic).ToList();
        var exact = names.SelectMany(n => all.Where(i => i.Name == n)).ToList();
        // Another name of the same method says what it takes: its parameters have the same names.
        var near = all.Where(i => !exact.Contains(i) && (!isConstructor || i.Kind == "constructor") && prefixes.Any(p => p == "_" ? i.Name.StartsWith(names[0] + "_", StringComparison.Ordinal) : i.Name.StartsWith(p, StringComparison.Ordinal))
            && i.Parameters.Length == parameters.Count(static p => !p.IsOut) && i.Parameters.Select(static p => p.Name).SequenceEqual(parameters.Where(static p => !p.IsOut).Select(static p => AbiModel.Snake(p.Name)))).ToList();
        if (exact.Count + near.Count == 0)
            return No(items.Any(i => names.Contains(i.Name)) ? items.Any(i => names.Contains(i.Name) && i.Function != null) ? "static or not" : "no C function" : "no such member");
        string why = "";
        foreach (var item in exact.Concat(near))
        {
            if (Call(owner, form, type, item, parameters, returns, isConstructor, self) is { } body) { Used.Add(item.Function!); return body; }
            why = why.Length == 0 ? Why : why;
        }
        return No(why);
    }

    // ---- A call ------------------------------------------------------------------------------------------------------------

    private sealed class Writer
    {
        public readonly List<string> Before = [], Fixed = [], Arguments = [], After = [];
        public int Names;
        public bool Text;
        public string Name(string of) => $"{of.TrimStart('@')}_{Names++}";
    }

    private string? Call(Type owner, Form form, AbiType type, AbiItem item, (string Name, Type Type, bool IsOut)[] parameters, Type? returns, bool isConstructor, string? instance)
    {
        if (!model.Functions.TryGetValue(item.Function!, out var declared)) return No("not in a header");
        var c = new Queue<AbiParameter>(declared);
        var w = new Writer();
        if (item.Receiver != null)
        {
            if (c.Count == 0) return No("no receiver");
            var self = c.Dequeue();
            if (form == Form.Value)
            {
                if (self.Type != $"const {type.Struct}*") return No("receiver " + self.Type);
                if (instance != null) w.Arguments.Add("&" + instance);
                else { w.Fixed.Add($"fixed ({format(owner)}* __self = &this)"); w.Arguments.Add("__self"); }
            }
            else if (self.Type == "FerroHandle") w.Arguments.Add("FerroHandle");
            else return No("receiver " + self.Type);
        }
        var taken = parameters.Where(static p => !p.IsOut).ToArray();
        // FerroUI takes the numbers of a struct one by one, under their names: contains(x, y) for Contains(Point).
        if (taken.Length < item.Parameters.Length)
        {
            var expanded = new List<(string Name, Type Type, bool IsOut)>();
            foreach (var p in taken)
            {
                var fields = HasLayout(p.Type) ? Fields(p.Type).ToArray() : [];
                if (fields.Length > 0 && item.Parameters.Skip(expanded.Count).Take(fields.Length).Select(static i => i.Name).SequenceEqual(fields.Select(static f => f.Snake)))
                    expanded.AddRange(fields.Select(f => p.Type.GetProperties().First(o => AbiModel.Snake(o.Name) == f.Snake)).Select(o => ($"{Escape(p.Name)}.{o.Name}", o.PropertyType, false)));
                else expanded.Add(p);
            }
            taken = [.. expanded];
        }
        if (taken.Length != item.Parameters.Length) return No("parameters");
        for (int i = 0; i < taken.Length; i++)
            if (!In(w, c, taken[i].Type, item.Parameters[i].Shape, Escape(taken[i].Name))) return null;
        var results = parameters.Where(static p => p.IsOut).ToArray();
        if (results.Length > 1) return No("several out parameters");
        string? last = null;
        if (results.Length == 1)
        {
            // bool TryGet(…, out T value)
            if (returns?.FullName != "System.Boolean" || !c.Any(static p => p.Name == "present")) return No("out parameter");
            if (Out(w, c, results[0].Type.GetElementType()!, "present") is not { } value) return null;
            // A text that is not there is none that can be read.
            w.Before.RemoveAll(static s => s.Contains("ThrowIfNull", StringComparison.Ordinal));
            foreach (var p in taken.Where(static p => p.Type.FullName == "System.String")) w.Before.Insert(0, $"if ({Escape(p.Name)} == null) {{ {Escape(results[0].Name)} = default; return false; }}");
            last = $"{Escape(results[0].Name)} = {value}; return __present != 0;";
        }
        else if (returns == null) { if (c.Count > 0) return No("returns " + c.Peek().Type); }
        else if (isConstructor)
        {
            if (c.Count != 1) return No("constructor returns " + (c.Count == 0 ? "nothing" : c.Peek().Type));
            var self = c.Dequeue();
            if (form == Form.Value && self.Type == type.Struct + "*") { w.Before.Add($"{format(owner)} __result;"); w.Arguments.Add("&__result"); last = "this = __result;"; }
            else if (form == Form.Owned && self.Type == "FerroHandle*") { w.Before.Add("ulong __result;"); w.Arguments.Add("&__result"); last = "_ferro = new(__result);"; }
            else return No("constructor of " + form);
        }
        else
        {
            if (Out(w, c, returns, null) is not { } value) return null;
            last = $"return {value};";
        }
        if (c.Count > 0) return No("rest " + c.Peek().Type);
        var sb = new StringBuilder("{ ");
        foreach (var s in w.Before) sb.Append(s).Append(' ');
        if (w.Text) sb.Append("int __status; ");
        foreach (var s in w.Fixed) sb.Append(s).Append(' ');
        var call = $"FerroAbi.{item.Function}({string.Join(", ", w.Arguments)})";
        var check = item.Name.StartsWith("parse", StringComparison.Ordinal) || item.Output.Contains("FormatError", StringComparison.Ordinal) ? "CheckFormat" : "Check";
        if (w.Text) sb.Append($"do __status = {call}; while (__text.Grow(__status)); FerroAbi.{check}(__status);");
        else sb.Append($"FerroAbi.{check}({call});");
        foreach (var s in w.After) sb.Append(' ').Append(s);
        if (last != null) sb.Append(' ').Append(last);
        return sb.Append(" }").ToString();
    }

    private static string Escape(string name) => name is "object" or "string" or "event" or "delegate" or "base" or "this" or "params" or "in" or "out" or "ref" or "new" or "default" or "operator" or "fixed" or "is" or "as" or "checked" or "lock" ? "@" + name : name;
    private static Type? Nullable(Type t) => t.IsConstructedGenericType && t.GetGenericTypeDefinition().FullName == "System.Nullable`1" ? t.GetGenericArguments()[0] : null;

    private static readonly Dictionary<string, (string C, string Cs)> Numbers = new(StringComparer.Ordinal)
    {
        ["System.Double"] = ("double", "double"), ["System.Single"] = ("float", "float"), ["System.Int32"] = ("int32_t", "int"), ["System.UInt32"] = ("uint32_t", "uint"), ["System.Int64"] = ("int64_t", "long"),
        ["System.UInt64"] = ("uint64_t", "ulong"), ["System.Byte"] = ("uint8_t", "byte"), ["System.SByte"] = ("int8_t", "sbyte"), ["System.Int16"] = ("int16_t", "short"), ["System.UInt16"] = ("uint16_t", "ushort"),
    };
    private static readonly Dictionary<string, string> Plain = Numbers.Values.ToDictionary(static v => v.C, static v => v.Cs, StringComparer.Ordinal);

    private bool Fail(string why) { Why = why; return false; }

    /// <summary>Passes <paramref name="e"/> as the next parameters of the C function.</summary>
    private bool In(Writer w, Queue<AbiParameter> c, Type t, string shape, string e)
    {
        if (t.IsByRef) return Fail("by reference");
        if (c.Count == 0) return Fail("too many parameters");
        var p = c.Dequeue();
        if (p.Type == "bool" && p.Name.StartsWith("has_", StringComparison.Ordinal) && shape.Contains("option<", StringComparison.Ordinal))
        {
            var inner = Nullable(t);
            w.Arguments.Add(inner != null ? $"(byte)({e}.HasValue ? 1 : 0)" : t.IsValueType ? "1" : $"(byte)({e} != null ? 1 : 0)");
            if (inner != null) { t = inner; e += ".GetValueOrDefault()"; }
            p = c.Dequeue();
        }
        else if (Nullable(t) != null && p.Type != "FerroHandle") return Fail("nullable in " + p.Type);
        if (p.Type == "const char*")
        {
            bool span = t.FullName?.StartsWith("System.ReadOnlySpan`1[[System.Char", StringComparison.Ordinal) == true;
            if (t.FullName != "System.String" && !span) return Fail($"text from {t.Name}");
            c.Dequeue();
            if (!span && !shape.Contains("option<", StringComparison.Ordinal)) w.Before.Add($"global::System.ArgumentNullException.ThrowIfNull({e});");
            var text = w.Name(e);
            w.Fixed.Add($"fixed (byte* {text} = FerroBound.Utf8({e}, stackalloc byte[256], out long {text}_length))");
            w.Arguments.Add(text); w.Arguments.Add(text + "_length");
            return true;
        }
        if (p.Type == "bool") { if (t.FullName != "System.Boolean") return Fail($"bool from {t.Name}"); w.Arguments.Add($"(byte)({e} ? 1 : 0)"); return true; }
        if (Plain.TryGetValue(p.Type, out var number))
        {
            if (t.FullName == "System.TimeSpan") { if (!shape.Contains("duration", StringComparison.Ordinal)) return Fail("time"); w.Arguments.Add($"{e}.Ticks / 10"); return true; }
            if (t.IsEnum) { if (!Same(t)) return Fail($"members of {t.Name}"); w.Arguments.Add($"({number}){e}"); return true; }
            if (t.FullName == "System.Char" && shape.EndsWith("char", StringComparison.Ordinal)) { w.Arguments.Add(e); return true; }
            if (!Numbers.TryGetValue(t.FullName ?? "", out var from)) return Fail($"{p.Type} from {t.Name}");
            w.Arguments.Add(from.Cs == number ? e : $"({number}){e}");
            return true;
        }
        if (p.Type == "FerroHandle") return Handle(w, t, shape, e);
        var plain = p.Type.Replace("const ", "").TrimEnd('*');
        if (model.Structs.ContainsKey(plain))
        {
            if (FormOf(t) is not (Form.Value, { } value) || value.Struct != plain) return Fail($"{plain} from {t.Name}");
            if (p.Type == plain) { w.Arguments.Add(e); return true; }
            var copy = w.Name(e.Split('.')[0]);
            w.Before.Add($"var {copy} = {e};"); w.Arguments.Add("&" + copy);
            return true;
        }
        return Fail($"{p.Type} ({Short(shape)})");
    }

    private bool Handle(Writer w, Type t, string shape, string e)
    {
        bool optional = shape.Contains("option<", StringComparison.Ordinal);
        if (t.FullName is "System.IFormatProvider" or "System.Globalization.CultureInfo" && shape.Contains("CultureInfo", StringComparison.Ordinal))
        {
            w.Arguments.Add($"FerroBound.Culture({e})");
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
        if (!shape.Contains("::" + type?.Name, StringComparison.Ordinal)) return Fail($"{Short(shape)} from {t.Name}");
        switch (form)
        {
            case Form.Owned when !WithHandle.Contains(t.FullName!): return Fail($"{t.Name} has no handle yet");
            case Form.Interface: return Fail($"{t.Name} has no handle yet");
            case Form.Element or Form.Owned:
                w.Arguments.Add(Nullable(t) != null ? $"{e}?.FerroHandle ?? 0" : optional && !t.IsValueType ? $"{e}?.FerroHandle ?? 0" : $"{e}.FerroHandle");
                w.After.Insert(0, $"GC.KeepAlive({e});");
                return true;
            default: return Fail($"{Short(shape)} from {t.Name}");
        }
    }

    /// <summary>Takes the result of the C function: the expression of it in C#.</summary>
    private string? Out(Writer w, Queue<AbiParameter> c, Type t, string? present)
    {
        if (c.Count == 0) return No("returns nothing");
        var p = c.Dequeue();
        if (p.Type == "char*")
        {
            if (t.FullName != "System.String") return No($"{t.Name} from text");
            c.Dequeue(); c.Dequeue();
            w.Text = true;
            w.Before.Add("byte* __room = stackalloc byte[256]; var __text = new FerroBound.Text(__room, 256);");
            w.Arguments.Add("__text.Room"); w.Arguments.Add("__text.Size"); w.Arguments.Add("__text.Length");
            if (c.Count == 0 || c.Peek().Name != "present") return "__text.Take()";
            c.Dequeue(); w.Before.Add("byte __present = 1;"); w.Arguments.Add("&__present");
            return present != null ? "__text.Take()" : "__present == 0 ? null! : __text.Take()";
        }
        bool optional = c.Count > 0 && c.Peek().Name == "present";
        var inner = Nullable(t);
        string? value = null;
        var type = p.Type.EndsWith('*') ? p.Type[..^1] : null;
        if (type == null) return No("returns " + p.Type);
        var want = inner ?? t;
        if (type == "bool") { if (want.FullName != "System.Boolean") return No($"{t.Name} from bool"); w.Before.Add("byte __result;"); value = "__result != 0"; }
        else if (Plain.TryGetValue(type, out var number))
        {
            w.Before.Add($"{number} __result;");
            if (want.FullName == "System.TimeSpan") value = "new global::System.TimeSpan(__result * 10)";
            else if (want.IsEnum) { if (!Same(want)) return No($"members of {want.Name}"); value = $"({format(want)})__result"; }
            else if (Numbers.TryGetValue(want.FullName ?? "", out var to)) value = to.Cs == number ? "__result" : $"({to.Cs})__result";
            else return No($"{t.Name} from {type}");
        }
        else if (type == "FerroHandle")
        {
            w.Before.Add("ulong __result;");
            if (want.FullName == "System.Object") return No("object has no handle yet");
            else if (FormOf(want).Form == Form.Owned && !WithHandle.Contains(want.FullName!) || FormOf(want).Form == Form.Interface) return No($"{want.Name} has no handle yet");
            else if (FormOf(want) is (Form.Element or Form.Owned, _) && inner == null) value = $"FerroObjects.Take<{format(want)}>(__result)!";
            else return No($"{t.Name} from a handle");
        }
        else if (model.Structs.ContainsKey(type))
        {
            if (FormOf(want) is not (Form.Value, { } found) || found.Struct != type) return No($"{t.Name} from {type}");
            w.Before.Add($"{format(want)} __result;"); value = "__result";
        }
        else return No($"{t.Name} from {p.Type}");
        w.Arguments.Add("&__result");
        if (optional)
        {
            c.Dequeue(); w.Before.Add("byte __present;"); w.Arguments.Add("&__present");
            if (present == null) value = inner != null ? $"__present != 0 ? {value} : null" : want.IsValueType ? $"__present != 0 ? {value} : default" : $"__present != 0 ? {value} : null!";
        }
        return value;
    }

    /// <summary>Whether the members of an enumeration have the same values in FerroUI.</summary>
    private bool Same(Type t)
    {
        if (FormOf(t) is not (Form.Enum, { } type)) return false;
        var theirs = type.Variants.ToDictionary(static v => v.Name, static v => v.Value, StringComparer.OrdinalIgnoreCase);
        return t.GetFields(BindingFlags.Public | BindingFlags.Static).All(f => theirs.TryGetValue(f.Name, out var v) && v == Convert.ToInt64(f.GetRawConstantValue(), System.Globalization.CultureInfo.InvariantCulture));
    }

    private static string Short(string shape) => System.Text.RegularExpressions.Regex.Replace(shape, @"ferroui_\w+(::\w+)*::", "");
}
