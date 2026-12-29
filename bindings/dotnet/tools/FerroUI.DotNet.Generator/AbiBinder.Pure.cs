using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Reflection;
using System.Text;

namespace FerroUI.DotNet.Generator;

/// <summary>Members whose function in FerroUI only computes: its body is written in place, where a call would cost more than it does.</summary>
internal sealed partial class AbiBinder
{
    /// <summary>Whether this generator writes the fields of a struct: another one is read through its properties.</summary>
    public Func<Type, bool>? Writes { get; set; }

    /// <summary>The members written in place.</summary>
    public int InPlaceMembers { get; private set; }

    /// <summary>The functions with structs by value that are written in place, with what is written: the library keeps those for the own tests, which ask both.</summary>
    public SortedDictionary<string, string> Computed { get; } = new(StringComparer.Ordinal);

    /// <summary>The functions that members call as methods of <c>FerroMath</c>: what does not fit into an expression.</summary>
    private readonly SortedDictionary<string, string> _maths = new(StringComparer.Ordinal);
    private readonly List<string> _mathsInTurn = [];
    private readonly Dictionary<string, Type> _byPath = new(StringComparer.Ordinal);

    public bool HasMaths => _maths.Count > 0;

    private sealed class NoFormException(string why) : Exception(why);

    private enum Gives { Value, Struct, Whether }

    /// <summary>A body in C#: the names it has there, with their shapes.</summary>
    private sealed class Body
    {
        public readonly Dictionary<string, (string Name, string Shape)> Names = new(StringComparer.Ordinal);
        public readonly HashSet<string> Taken = new(StringComparer.Ordinal);
        public Gives Gives;
        /// <summary>The names that get another value after their first.</summary>
        public readonly HashSet<string> Set = new(StringComparer.Ordinal);
        /// <summary>The result as a parameter, where a method gives whether there is one.</summary>
        public string Out = "";
        /// <summary>What calls the function: what it refuses is refused there, with the words FerroUI has for it.</summary>
        public Func<string?>? Asks;
    }

    private string? InPlace(Type owner, AbiItem item, (string Name, Type Type, bool IsOut)[] parameters, Type? returns, bool isConstructor, string? instance, Func<string?> call)
    {
        if (!model.Pure.TryGetValue(item.Path, out var function)) return null;
        var body = new Body { Asks = call };
        var given = parameters.Where(static p => !p.IsOut).ToArray();
        var asked = function.Parameters;
        if (item.Receiver != null)
        {
            if (asked is not [{ Name: "self" } self, ..]) return null;
            body.Names["self"] = (instance ?? "this", self.Shape);
            asked = asked[1..];
        }
        if (asked.Length != given.Length || !given.Zip(asked).All(pair => Fits(pair.First.Type, pair.Second.Shape))) return null;
        foreach (var (p, a) in given.Zip(asked)) body.Names[a.Name] = (Escape(p.Name), a.Shape);
        foreach (var p in parameters) body.Taken.Add(p.Name);
        if (instance != null) body.Taken.Add(instance);
        if (parameters.Where(static p => p.IsOut).ToArray() is { Length: > 0 } results)
        {
            if (results is not [{ } only] || returns?.FullName != "System.Boolean" || Inner(function.Returns) is not { } inner || !Fits(only.Type.GetElementType()!, inner)) return null;
            (body.Gives, body.Out) = (Gives.Whether, Escape(only.Name));
        }
        else if (isConstructor) { if (!Fits(owner, function.Returns)) return null; body.Gives = Gives.Struct; }
        else if (returns == null || !Fits(returns, function.Returns)) return null;
        int known = _mathsInTurn.Count;
        try
        {
            // What only calls another function that may refuse is that one, with what it is given in the places of its parameters: the refusal is one of this member.
            while (function.Expression is { Op: "call" } calls && model.Pure[calls.Text] is var called && called.Body.Any(MayRefuse) && calls.Parts.All(IsCheap))
            {
                var names = called.Parameters.Zip(calls.Parts).ToDictionary(static pair => pair.First.Name, pair => (Show(body, pair.Second, 16), pair.First.Shape), StringComparer.Ordinal);
                body.Names.Clear();
                foreach (var (name, shown) in names) body.Names[name] = shown;
                function = called;
            }
            Sets(body, function.Body);
            string written, unknown = Unknown(owner, given, call);
            // What a constructor makes are the fields of this one.
            if (isConstructor && function.Expression is { } made && Expand(made, null) is { Op: "new" } fields) written = $"{{ {unknown}{Fill(body, owner, fields)} }}";
            else if (unknown.Length == 0 && function.Expression is { } expression && body.Gives == Gives.Value) written = $"=> {Show(body, Expand(expression, null), 0)};";
            else written = "{ " + unknown + Statements(body, function.Body, owner) + " }";
            InPlaceMembers++;
            if (item.ByValue is { } byValue) Computed[byValue] = written;
            return written;
        }
        catch (NoFormException)
        {
            // Nor is what was written for it alone.
            foreach (var name in _mathsInTurn.Skip(known)) _maths.Remove(name);
            _mathsInTurn.RemoveRange(known, _mathsInTurn.Count - known);
            return null;
        }
    }

    private static bool MayRefuse(Tree statement) => statement.Op == "refuse" || statement.Parts.Any(MayRefuse);

    /// <summary>The fields of the struct a constructor makes, from the one its function makes.</summary>
    private string Fill(Body body, Type owner, Tree made)
        => string.Join(" ", made.Parts.Select(f => $"this.{FieldOf(owner, f.Text)} = {(IsNumber(owner, f.Text, ShapeOf(body, f.Parts[0])) ? "(int)" + Show(body, f.Parts[0], 14) : Show(body, f.Parts[0], 0))};"));

    /// <summary>Whether a struct has a member of an enumeration as its number: no property of the public API has the name of the field, which would say its type.</summary>
    private bool IsNumber(Type owner, string field, string shape) => shape.StartsWith("enum:", StringComparison.Ordinal) && Writes?.Invoke(owner) == true && Field(owner, field) is { Type: "int" };

    /// <summary>Where a struct keeps its fields to itself, FerroUI says of a number that is no member of its enumeration that it is none.</summary>
    private string Unknown(Type owner, (string Name, Type Type, bool IsOut)[] given, Func<string?> call)
    {
        if (FormOf(owner).Type is not { ValueStruct: not null }) return "";
        var tests = given.Where(static p => p.Type.IsEnum).Select(p =>
        {
            var values = p.Type.GetFields(BindingFlags.Public | BindingFlags.Static).Select(static f => Convert.ToInt64(f.GetRawConstantValue(), CultureInfo.InvariantCulture)).Order().ToArray();
            return values.SequenceEqual(Enumerable.Range(0, values.Length).Select(static i => (long)i)) ? $"(uint){Escape(p.Name)} > {values.Length - 1}u" : throw new NoFormException(p.Type.Name);
        }).ToArray();
        return tests.Length == 0 ? "" : $"if ({string.Join(" || ", tests)}) {{ {Asked(call)} }} ";
    }

    /// <summary>The call of the function in place of what is written here.</summary>
    private static string Asked(Func<string?>? call)
        => call?.Invoke() is not { } body ? throw new NoFormException("a refusal") : body.StartsWith("=> ", StringComparison.Ordinal) ? $"return {body[3..]}" : body.Contains("return ", StringComparison.Ordinal) ? body : body + " return;";

    // ---- Types -------------------------------------------------------------------------------------------------------------

    /// <summary>The shape of the value of an optional one.</summary>
    private static string? Inner(string shape) => shape.StartsWith("option<", StringComparison.Ordinal) ? shape["option<".Length..^1] : null;

    private bool Fits(Type t, string shape)
    {
        if (Nullable(t) is { } nullable) return Inner(shape) is { } inner && Fits(nullable, inner);
        if (shape == "bool") return t.FullName == "System.Boolean";
        if (Numbers.TryGetValue(t.FullName ?? "", out var number)) return RustNumbers.GetValueOrDefault(number.Cs) == shape;
        var (form, type) = FormOf(t);
        return shape == "struct:" + type?.Path ? form == Form.Value && HasLayout(t) : shape == "enum:" + type?.Path && form == Form.Enum && Same(t);
    }

    /// <summary>The struct or enumeration of the public API that stands for one of FerroUI.</summary>
    private Type Named(string path)
    {
        if (_byPath.Count == 0)
            foreach (var t in PlainCode.Context!.GetAssemblies().Where(a => a.GetName().Name!.StartsWith(ProjectionProfile.Current.Source.AssemblyPrefix, StringComparison.Ordinal)).SelectMany(static a => a.GetExportedTypes())
                         .Where(static t => t.IsValueType && !t.IsGenericType).OrderBy(static t => t.FullName!.Length).ThenBy(static t => t.FullName, StringComparer.Ordinal))
                if (FormOf(t) is (Form.Value or Form.Enum, { } type)) _byPath.TryAdd(type.Path, t);
        if (!_byPath.TryGetValue(path, out var found)) throw new NoFormException(path);
        if (found.IsEnum ? !Same(found) : !HasLayout(found)) throw new NoFormException(path);
        return found;
    }

    private string TypeOf(string shape) => shape == "bool" ? "bool" : Inner(shape) is { } inner ? TypeOf(inner) + "?" : shape.Contains(':') ? format(Named(shape[(shape.IndexOf(':') + 1)..]))
        : RustNumbers.FirstOrDefault(pair => pair.Value == shape).Key ?? throw new NoFormException(shape);

    /// <summary>The place of a field: the field itself in the package that has the struct, elsewhere its property.</summary>
    private string FieldOf(Type t, string snake)
        => Writes?.Invoke(t) == true && Field(t, snake) is { } field ? field.Name
            : PublicField(t, snake)?.Name ?? t.GetProperties(BindingFlags.Public | BindingFlags.Instance).FirstOrDefault(p => AbiModel.Snake(p.Name) == AbiModel.Named(snake))?.Name ?? throw new NoFormException($"{t.Name}.{snake}");

    private static readonly HashSet<string> Tests = ["==", "!=", "<", "<=", ">", ">=", "&&", "||", "!", "is_nan", "is_finite", "is_infinite", "is_sign_negative", "is_some"];

    private string ShapeOf(Body body, Tree e) => e.Op switch
    {
        Tree.Name => body.Names.TryGetValue(e.Text, out var known) ? known.Shape : throw new NoFormException(e.Text),
        "." => model.Types[ShapeOf(body, e.Parts[0])["struct:".Length..]] is var type && Array.IndexOf(type.Fields, e.Text) is >= 0 and var at ? type.FieldShapes[at] : throw new NoFormException(e.Text),
        "new" or "default" => "struct:" + e.Text,
        "enum" => "enum:" + e.Text,
        "call" => model.Pure[e.Text].Returns,
        "as" => e.Text,
        "some" => $"option<{ShapeOf(body, e.Parts[0])}>",
        "?" => ShapeOf(body, e.Parts[1]),
        "none" or "tuple" => throw new NoFormException(e.Op),
        _ => Tests.Contains(e.Op) ? "bool" : e.Parts.Length == 0 ? e.Op : ShapeOf(body, e.Parts[0]),
    };

    // ---- Expressions in place of calls -------------------------------------------------------------------------------------

    /// <summary>Whether a value can stand in more than one place: a name, a number, a field of one of these.</summary>
    private static bool IsCheap(Tree e) => e.Op is "." or "neg" ? IsCheap(e.Parts[0]) : e.Parts.Length == 0 && e.Op != "default" || e.Op == "enum";

    /// <summary>Whether <paramref name="value"/> can take the place of a parameter without being computed twice.</summary>
    private static bool Takes(Tree of, string parameter, Tree value)
    {
        int uses = of.Uses(parameter);
        if (uses <= 1 || IsCheap(value)) return true;
        // Of a new struct whose fields alone are asked for, each field takes its place.
        return value.Op == "new" && OnlyFields(of, parameter) && value.Parts.All(f => IsCheap(f.Parts[0]) || FieldUses(of, parameter, f.Text) <= 1);
    }

    private static bool OnlyFields(Tree e, string name) => e.Op == "." && e.Parts[0] is { Op: Tree.Name } || !(e.Op == Tree.Name && e.Text == name) && e.Parts.All(p => OnlyFields(p, name));
    private static int FieldUses(Tree e, string name, string field) => (e is { Op: ".", Parts: [{ Op: Tree.Name } of] } && of.Text == name && e.Text == field ? 1 : 0) + e.Parts.Sum(p => FieldUses(p, name, field));

    /// <summary>An expression with the functions it calls in their places, as far as they are expressions, and its names with what stands for them.</summary>
    private Tree Expand(Tree e, IReadOnlyDictionary<string, Tree>? with)
    {
        if (e.Op == Tree.Name) return with is null ? e : with.TryGetValue(e.Text, out var given) ? given : throw new NoFormException(e.Text);
        var parts = e.Parts.Select(p => Expand(p, with)).ToArray();
        switch (e.Op)
        {
            case "." when parts[0].Op == "new": return parts[0].Parts.First(f => f.Text == e.Text).Parts[0];
            case "." when parts[0].Op == "default": return Zero(parts[0].Text, e.Text);
            case "call" when model.Pure[e.Text] is { Expression: { } body } called && called.Parameters.Zip(parts).All(pair => Takes(body, pair.First.Name, pair.Second)):
                return Expand(body, called.Parameters.Zip(parts).ToDictionary(static pair => pair.First.Name, static pair => pair.Second, StringComparer.Ordinal));
            case "==" or "!=" when (parts[0].Op is "new" or "default" || parts[1].Op is "new" or "default") && parts.All(static p => IsCheap(p) || p.Op is "new" or "default"):
                // Compared with a new struct, the fields are compared.
                var type = model.Types[parts.First(static p => p.Op is "new" or "default").Text];
                return type.Fields.Select(f => Expand(new Tree(e.Op, [Part(parts[0], f), Part(parts[1], f)]), null)).Aggregate((all, one) => new Tree(e.Op == "==" ? "&&" : "||", [all, one]));
        }
        return e with { Parts = parts };
    }

    private Tree Part(Tree of, string field) => of.Op == "new" ? of.Parts.First(f => f.Text == field).Parts[0] : of.Op == "default" ? Zero(of.Text, field) : new Tree(".", [of], field);

    private Tree Zero(string path, string field)
    {
        var type = model.Types[path];
        var shape = type.FieldShapes[Array.IndexOf(type.Fields, field)];
        if (shape.StartsWith("struct:", StringComparison.Ordinal)) return new("default", [], shape["struct:".Length..]);
        if (shape.StartsWith("enum:", StringComparison.Ordinal)) return model.Types[shape["enum:".Length..]] is var values ? new("enum", [new(Tree.Name, [], values.Variants.First(static v => v.Value == 0).Name)], values.Path) : throw new NoFormException(shape);
        return shape == "bool" ? new("bool", [], "false") : new(shape, [], shape[0] == 'f' ? "0.0" : "0");
    }

    // ---- C# ----------------------------------------------------------------------------------------------------------------

    private static readonly Dictionary<string, int> Binds = new(StringComparer.Ordinal)
    {
        ["*"] = 13, ["/"] = 13, ["%"] = 13, ["+"] = 12, ["-"] = 12, ["<"] = 10, ["<="] = 10, [">"] = 10, [">="] = 10, ["=="] = 9, ["!="] = 9, ["&"] = 8, ["^"] = 7, ["|"] = 6, ["&&"] = 5, ["||"] = 4,
    };

    private static readonly Dictionary<string, string> Maths = new(StringComparer.Ordinal)
    {
        ["abs"] = "Abs", ["sqrt"] = "Sqrt", ["sin"] = "Sin", ["cos"] = "Cos", ["tan"] = "Tan", ["asin"] = "Asin", ["acos"] = "Acos", ["atan"] = "Atan", ["atan2"] = "Atan2", ["ceil"] = "Ceiling", ["floor"] = "Floor",
        ["trunc"] = "Truncate", ["round_ties_even"] = "Round", ["min"] = "Min", ["max"] = "Max", ["is_nan"] = "IsNaN", ["is_finite"] = "IsFinite", ["is_infinite"] = "IsInfinity", ["is_sign_negative"] = "IsNegative",
    };

    /// <summary>An expression in C#, in parentheses where <paramref name="outer"/> binds more than it does.</summary>
    private string Show(Body body, Tree e, int outer)
    {
        string Within(int own, string text) => own < outer ? $"({text})" : text;
        switch (e.Op)
        {
            case Tree.Name: return body.Names.TryGetValue(e.Text, out var name) ? name.Name : throw new NoFormException(e.Text);
            case "bool" or "i32": return e.Text;
            case "f64" or "f32":
                var (type, suffix) = e.Op == "f64" ? ("double", "") : ("float", "f");
                return e.Text switch { "inf" => type + ".PositiveInfinity", "-inf" => type + ".NegativeInfinity", "nan" => type + ".NaN", "max" => type + ".MaxValue", "min" => type + ".MinValue", _ => (e.Text.AsSpan().IndexOfAny('.', 'e') >= 0 ? e.Text : e.Text + ".0") + suffix };
            case "u32": return e.Text + "u";
            case "i64": return e.Text + "L";
            case "u64": return e.Text + "UL";
            case "u8" or "u16" or "i8" or "i16": return Within(14, $"({TypeOf(e.Op)}){e.Text}");
            case ".":
                var of = e.Parts[0];
                var (struct_, shape) = (Named(ShapeOf(body, of)["struct:".Length..]), ShapeOf(body, e));
                var field = FieldOf(struct_, e.Text);
                field = Show(body, of, 16) is var place && place == "this" ? field : $"{place}.{field}";
                return IsNumber(struct_, e.Text, shape) ? Within(14, $"({TypeOf(shape)}){field}") : field;
            case "default": return $"default({format(Named(e.Text))})";
            case "enum":
                var members = Named(e.Text);
                return $"{format(members)}.{members.GetFields(BindingFlags.Public | BindingFlags.Static).FirstOrDefault(f => string.Equals(f.Name, Plainly(e.Parts[0].Text), StringComparison.OrdinalIgnoreCase))?.Name ?? throw new NoFormException(e.Text)}";
            case "new": return New(body, Named(e.Text), e);
            case "call":
                var function = model.Pure[e.Text];
                return $"FerroMath.{Method(function)}({string.Join(", ", e.Parts.Select(p => Show(body, p, 0)))})";
            case "as": return Within(14, $"({TypeOf(e.Text)}){Show(body, e.Parts[0], 14)}");
            case "!" when e.Parts[0].Op == "!": return Show(body, e.Parts[0].Parts[0], outer);
            case "neg" or "!": return Within(14, (e.Op == "!" ? "!" : "-") + (Show(body, e.Parts[0], 14) is var inner && inner[0] == '-' ? $"({inner})" : inner));
            case "?": return Within(2, $"{Show(body, e.Parts[0], 3)} ? {Show(body, e.Parts[1], 3)} : {Show(body, e.Parts[2], 3)}");
            case "some": return Show(body, e.Parts[0], outer);
            case "none": return "null";
            case "is_some": return Show(body, e.Parts[0], 16) + ".HasValue";
        }
        if (Binds.TryGetValue(e.Op, out int own))
        {
            var (left, right) = (e.Parts[0], e.Parts[1]);
            if (e.Op is "==" or "!=" && ShapeOf(body, left).StartsWith("struct:", StringComparison.Ordinal))
                return $"{(e.Op == "!=" ? "!" : "")}{(Show(body, left, 16) is var self && self == "this" ? "" : self + ".")}Equals({Show(body, right, 0)})";
            return Within(own, $"{Show(body, left, own)} {e.Op} {Show(body, right, own + 1)}");
        }
        if (!Maths.TryGetValue(e.Op, out var math)) throw new NoFormException(e.Op);
        bool single = ShapeOf(body, e.Parts[0]) == "f32";
        var home = math.StartsWith("Is", StringComparison.Ordinal) ? single ? "float" : "double" : single ? "global::System.MathF" : "global::System.Math";
        return $"{home}.{math}({string.Join(", ", e.Parts.Select(p => Show(body, p, 0)))})";
    }

    /// <summary>A new struct: the constructor that sets each field from a parameter, or the public fields.</summary>
    private string New(Body body, Type t, Tree made)
    {
        string Value(string field) => Show(body, made.Parts.First(p => AbiModel.Named(p.Text) == AbiModel.Named(field)).Parts[0], 0);
        foreach (var c in t.GetConstructors())
        {
            var ps = c.GetParameters();
            if (ps.Length != made.Parts.Length) continue;
            if (ps.All(p => made.Parts.Any(f => AbiModel.Named(f.Text) == AbiModel.Snake(p.Name!)) && Field(t, AbiModel.Snake(p.Name!)) is { } field && field.Type == format(p.ParameterType)))
                return $"new {format(t)}({string.Join(", ", ps.Select(p => Value(AbiModel.Snake(p.Name!))))})";
            // Another name than the field has: what FerroUI's function of the constructor does with it says which one it sets.
            if (FormOf(t).Type is not { } type) continue;
            foreach (var function in (model.Members.GetValueOrDefault(type.Path) ?? []).Where(static i => i.Kind == "constructor").Select(i => model.Pure.GetValueOrDefault(i.Path)).OfType<PureFunction>())
                if (function.Expression is { Op: "new" } fields && fields.Parts.All(static f => f.Parts[0].Op == Tree.Name) && function.Parameters.Select(static p => AbiModel.Named(p.Name)).SequenceEqual(ps.Select(static p => AbiModel.Snake(p.Name!)))
                    && ps.Zip(function.Parameters).All(pair => Fits(pair.First.ParameterType, pair.Second.Shape)) && function.Parameters.All(p => fields.Uses(p.Name) == 1))
                    return $"new {format(t)}({string.Join(", ", function.Parameters.Select(p => Value(fields.Parts.First(f => f.Parts[0].Text == p.Name).Text)))})";
        }
        if (made.Parts.All(f => PublicField(t, f.Text) is { IsInitOnly: false }))
            return $"new {format(t)} {{ {string.Join(", ", made.Parts.Select(f => $"{PublicField(t, f.Text)!.Name} = {Show(body, f.Parts[0], 0)}"))} }}";
        throw new NoFormException("no constructor of " + t.Name);
    }

    private string Statements(Body body, IEnumerable<Tree> statements, Type? made = null) => string.Join(" ", statements.Select(s => Statement(body, s, made)).Where(static s => s.Length > 0));

    private static void Sets(Body body, IEnumerable<Tree> parts)
    {
        foreach (var part in parts)
        {
            if (part.Op == "set") body.Set.Add(part.Text);
            Sets(body, part.Parts);
        }
    }

    /// <summary>A statement in C#; <paramref name="made"/> is the struct a constructor makes.</summary>
    private string Statement(Body body, Tree s, Type? made)
    {
        switch (s.Op)
        {
            case "let":
                var value = Expand(s.Parts[0], null);
                // Another name for what has one.
                if (value.Op == Tree.Name && !body.Set.Contains(s.Text) && !body.Set.Contains(value.Text)) { body.Names[s.Text] = body.Names[value.Text]; return ""; }
                var shape = ShapeOf(body, value);
                var shown = Show(body, value, 0);
                return $"{(shape.StartsWith("option<", StringComparison.Ordinal) ? TypeOf(shape) : "var")} {Local(body, s.Text, shape)} = {shown};";
            case "set": return $"{body.Names[s.Text].Name} = {Show(body, Expand(s.Parts[0], null), 0)};";
            case "if":
                var test = Show(body, Expand(s.Parts[0], null), 0);
                return $"if ({test}) {{ {Statements(body, s.Parts[1].Parts, made)} }}" + (s.Parts.Length > 2 ? $" else {{ {Statements(body, s.Parts[2].Parts, made)} }}" : "");
            case "match":
                var option = Expand(s.Parts[0], null);
                var tested = Show(body, option, 9);
                var inner = Inner(ShapeOf(body, option)) ?? throw new NoFormException("match");
                return $"if ({tested} is {{ }} {Local(body, s.Text, inner)}) {{ {Statements(body, s.Parts[1].Parts, made)} }}{(s.Parts[2].Parts.Length == 0 ? "" : $" else {{ {Statements(body, s.Parts[2].Parts, made)} }}")}";
            case "refuse": return Asked(body.Asks);
            case "fail": return $"throw new global::System.InvalidOperationException({Microsoft.CodeAnalysis.CSharp.SymbolDisplay.FormatLiteral(s.Text, true)});";
            case "return":
                var result = Expand(s.Parts[0], null);
                return body.Gives switch
                {
                    Gives.Struct when result.Op == "new" => Fill(body, made!, result) + " return;",
                    Gives.Struct => $"this = {Show(body, result, 0)}; return;",
                    Gives.Whether when result.Op == "none" => $"{body.Out} = default; return false;",
                    Gives.Whether when result.Op == "some" => $"{body.Out} = {Show(body, result.Parts[0], 0)}; return true;",
                    Gives.Whether => throw new NoFormException("an option of another function"),
                    _ => $"return {Show(body, result, 0)};",
                };
            default: throw new NoFormException(s.Op);
        }
    }

    private static string Local(Body body, string name, string shape)
    {
        var own = name;
        while (!body.Taken.Add(own)) own += "_";
        body.Names[name] = (Escape(own), shape);
        return Escape(own);
    }

    // ---- Functions of their own --------------------------------------------------------------------------------------------

    /// <summary>The method of <c>FerroMath</c> for a function that members call.</summary>
    private string Method(PureFunction function)
    {
        var words = function.Path.Split("::");
        var name = string.Concat(words.TakeLast(2).Select(static word => string.Concat(word.Split('_', StringSplitOptions.RemoveEmptyEntries).Select(static part => char.ToUpperInvariant(part[0]) + part[1..]))));
        if (_maths.ContainsKey(name)) return name;
        _maths[name] = "";
        _mathsInTurn.Add(name);
        var body = new Body();
        Sets(body, function.Body);
        foreach (var p in function.Parameters) { body.Names[p.Name] = (Escape(p.Name), p.Shape); body.Taken.Add(p.Name); }
        var parameters = string.Join(", ", function.Parameters.Select(p => $"{(p.Shape.StartsWith("struct:", StringComparison.Ordinal) ? "in " : "")}{TypeOf(p.Shape)} {Escape(p.Name)}"));
        var written = function.Expression is { } expression ? $"=> {Show(body, Expand(expression, null), 0)};" : "{ " + Statements(body, function.Body) + " }";
        var inlined = function.Body.Sum(static s => s.Size) <= 80 ? "[global::System.Runtime.CompilerServices.MethodImpl(global::System.Runtime.CompilerServices.MethodImplOptions.AggressiveInlining)] " : "";
        _maths[name] = $"{inlined}internal static {TypeOf(function.Returns)} {name}({parameters}) {written}";
        return name;
    }

    private void EmitMaths(StringBuilder sb)
    {
        if (_maths.Count == 0) return;
        sb.AppendLine().AppendLine("    /// <summary>The functions of FerroUI that only compute, for members that are written in place.</summary>").AppendLine("    internal static class FerroMath").AppendLine("    {");
        foreach (var (_, method) in _maths) sb.AppendLine("        " + method);
        sb.AppendLine("    }");
    }
}
