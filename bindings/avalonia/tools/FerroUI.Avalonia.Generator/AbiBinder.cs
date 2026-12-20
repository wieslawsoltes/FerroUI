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
internal sealed class AbiBinder(AbiModel model, Func<Type, string> format)
{
    private readonly Dictionary<Type, (Form Form, AbiType? Type)> _forms = [];
    public SortedSet<string> Used { get; } = new(StringComparer.Ordinal);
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
            var property = owner.GetProperties(BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance).FirstOrDefault(p => AbiModel.Snake(p.Name) == snake);
            var cs = c == "bool" ? "bool" : property is { PropertyType: { IsEnum: true } e } ? format(e) : Plain.TryGetValue(c, out var number) ? number
                : model.TypesByName.Values.SelectMany(static a => a).FirstOrDefault(a => a.Struct == c) is { } inner && property != null && FormOf(property.PropertyType).Type == inner ? format(property.PropertyType) : null;
            yield return (FieldName(snake), cs ?? "", snake);
        }
    }

    private (string Name, string Type, string Snake)? Field(Type owner, string snake)
        => Fields(owner).FirstOrDefault(f => f.Snake == snake) is { Name: not null } field ? field : null;

    /// <summary>Whether a struct can be declared with the C layout: each of its fields has a type in C#.</summary>
    public bool HasLayout(Type owner) => FormOf(owner).Form == Form.Value && Fields(owner).ToArray() is { Length: > 0 } fields && fields.All(static f => f.Type.Length > 0);

    public string? Method(Type owner, MethodInfo m)
    {
        if (m.IsGenericMethod) return No("generic method");
        var snake = AbiModel.Snake(m.Name);
        if (m.Name == "Deconstruct" && m.GetParameters() is { Length: > 1 } parts && parts.All(p => p.IsOut && owner.GetProperties().Any(o => o.Name.Equals(p.Name, StringComparison.OrdinalIgnoreCase))))
            return "{ " + string.Join(" ", parts.Select(p => $"{Escape(p.Name!)} = this.{owner.GetProperties().First(o => o.Name.Equals(p.Name, StringComparison.OrdinalIgnoreCase)).Name};")) + " }";
        var ps = m.GetParameters().Select(static p => (p.Name!, p.ParameterType, p.IsOut)).ToArray();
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
        // What only sets the fields is no call.
        if (HasLayout(owner) && Fields(owner).ToArray() is var fields && ps.Length == fields.Length && ps.All(p => fields.Any(f => f.Snake == AbiModel.Snake(p.Name!) && f.Type == format(p.ParameterType))))
            return "{ " + string.Join(" ", ps.Select(p => $"{FieldName(AbiModel.Snake(p.Name!))} = {Escape(p.Name!)};")) + " }";
        return Bind(owner, ["new"], true, c.GetParameters().Select(static p => (p.Name!, p.ParameterType, p.IsOut)).ToArray(), owner, [""], isConstructor: true);
    }

    public static string FieldName(string snake) => "_" + snake;

    private string? No(string why) { Why = why; return null; }

    private string? Bind(Type owner, string[] names, bool isStatic, (string Name, Type Type, bool IsOut)[] parameters, Type? returns, string[] prefixes, bool isConstructor = false)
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
            if (Call(owner, form, type, item, parameters, returns, isConstructor) is { } body) { Used.Add(item.Function!); return body; }
            why = why.Length == 0 ? Why : why;
        }
        return No(why);
    }

    // ---- A call ------------------------------------------------------------------------------------------------------------

    private sealed class Writer
    {
        public readonly List<string> Before = [], Fixed = [], Arguments = [], After = [];
        public int Names;
        public string Name(string of) => $"{of.TrimStart('@')}_{Names++}";
    }

    private string? Call(Type owner, Form form, AbiType type, AbiItem item, (string Name, Type Type, bool IsOut)[] parameters, Type? returns, bool isConstructor)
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
                w.Fixed.Add($"fixed ({format(owner)}* self = &this)"); w.Arguments.Add("self");
            }
            else if (self.Type == "FerroHandle") w.Arguments.Add("FerroHandle");
            else return No("receiver " + self.Type);
        }
        var taken = parameters.Where(static p => !p.IsOut).ToArray();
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
            last = $"{Escape(results[0].Name)} = {value}; return present != 0;";
        }
        else if (returns == null) { if (c.Count > 0) return No("returns " + c.Peek().Type); }
        else if (isConstructor)
        {
            if (c.Count != 1) return No("constructor returns " + (c.Count == 0 ? "nothing" : c.Peek().Type));
            var self = c.Dequeue();
            if (form == Form.Value && self.Type == type.Struct + "*") { w.Before.Add($"{format(owner)} result;"); w.Arguments.Add("&result"); last = "this = result;"; }
            else if (form == Form.Owned && self.Type == "FerroHandle*") { w.Before.Add("ulong result;"); w.Arguments.Add("&result"); last = "_ferro = new(result);"; }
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
        foreach (var s in w.Fixed) sb.Append(s).Append(' ');
        sb.Append($"FerroAbi.Check(FerroAbi.{item.Function}({string.Join(", ", w.Arguments)}));");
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
            var text = w.Name(e);
            w.Fixed.Add($"fixed (byte* {text} = FerroText.Utf8({e}, stackalloc byte[256], out long {text}_length))");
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
        if (t.FullName == "System.Object" || shape.Contains("AnyValue", StringComparison.Ordinal))
        {
            var any = w.Name("any");
            w.Before.Add($"using var {any} = FerroValue.Of({e});"); w.Arguments.Add(any + ".Handle");
            return true;
        }
        var (form, type) = FormOf(Nullable(t) ?? t);
        if (!shape.Contains("::" + type?.Name, StringComparison.Ordinal)) return Fail($"{Short(shape)} from {t.Name}");
        switch (form)
        {
            case Form.Element or Form.Owned:
                w.Arguments.Add(Nullable(t) != null ? $"{e}?.FerroHandle ?? 0" : optional && !t.IsValueType ? $"{e}?.FerroHandle ?? 0" : $"{e}.FerroHandle");
                w.After.Insert(0, $"GC.KeepAlive({e});");
                return true;
            case Form.Interface:
                var of = w.Name("handle");
                w.Before.Add($"using var {of} = FerroObjects.HandleOf({e});"); w.Arguments.Add(of + ".Handle");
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
            w.Before.Add("var text = new FerroText.Result(stackalloc byte[256]); do");
            w.Arguments.Add("text.Room"); w.Arguments.Add("text.Size"); w.Arguments.Add("text.Length");
            if (c.Count > 0 && c.Peek().Name == "present") { c.Dequeue(); w.Before.Insert(0, "byte present = 1;"); w.Arguments.Add("&present"); w.After.Add("while (text.Grow());"); return present != null ? "text.ToString()" : "present == 0 ? null! : text.ToString()"; }
            w.After.Add("while (text.Grow());");
            return "text.ToString()";
        }
        bool optional = c.Count > 0 && c.Peek().Name == "present";
        var inner = Nullable(t);
        string? value = null;
        var type = p.Type.EndsWith('*') ? p.Type[..^1] : null;
        if (type == null) return No("returns " + p.Type);
        var want = inner ?? t;
        if (type == "bool") { if (want.FullName != "System.Boolean") return No($"{t.Name} from bool"); w.Before.Add("byte result;"); value = "result != 0"; }
        else if (Plain.TryGetValue(type, out var number))
        {
            w.Before.Add($"{number} result;");
            if (want.FullName == "System.TimeSpan") value = "new global::System.TimeSpan(result * 10)";
            else if (want.IsEnum) { if (!Same(want)) return No($"members of {want.Name}"); value = $"({format(want)})result"; }
            else if (Numbers.TryGetValue(want.FullName ?? "", out var to)) value = to.Cs == number ? "result" : $"({to.Cs})result";
            else return No($"{t.Name} from {type}");
        }
        else if (type == "FerroHandle")
        {
            w.Before.Add("ulong result;");
            if (want.FullName == "System.Object") value = "FerroValue.Take(result)!";
            else if (FormOf(want) is (Form.Element or Form.Owned or Form.Interface, _) && inner == null) value = $"FerroObjects.Take<{format(want)}>(result)!";
            else return No($"{t.Name} from a handle");
        }
        else if (model.Structs.ContainsKey(type))
        {
            if (FormOf(want) is not (Form.Value, { } found) || found.Struct != type) return No($"{t.Name} from {type}");
            w.Before.Add($"{format(want)} result;"); value = "result";
        }
        else return No($"{t.Name} from {p.Type}");
        w.Arguments.Add("&result");
        if (optional)
        {
            c.Dequeue(); w.Before.Add("byte present;"); w.Arguments.Add("&present");
            if (present == null) value = inner != null ? $"present != 0 ? {value} : null" : want.IsValueType ? $"present != 0 ? {value} : default" : $"present != 0 ? {value} : null!";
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
