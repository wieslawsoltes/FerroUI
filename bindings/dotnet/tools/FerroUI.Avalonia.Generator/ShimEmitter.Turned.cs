using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Text.RegularExpressions;

namespace FerroUI.Avalonia.Generator;

/// <summary>Static classes whose methods turn a value into one of another package, as those between the values of FerroUI and Skia's (<c>turned</c> in <c>bind.json</c>):
/// FerroUI has each in one Rust file, and the method does what the function of its name does there, with the names the types have in .NET.</summary>
/// <remarks>What is read is one expression: a <c>match</c> over the members of an enumeration or the constants of a type, a constructor, fields and casts, and another function
/// of the file. A function that does more is none of these, and its method is not written here.</remarks>
internal sealed partial class ShimEmitter
{
    /// <summary>A function of such a file: its parameters and the expression it is.</summary>
    private sealed record Turning(string[] Parameters, Tree Body);

    private readonly Dictionary<string, Dictionary<string, Turning>> _turnings = new(StringComparer.Ordinal);

    /// <summary>The body of a method that is such a function.</summary>
    private string? Turned(Type owner, MethodInfo m)
    {
        if (!_table.Turned.TryGetValue(owner.FullName ?? "", out var file)) return null;
        if (!_turnings.TryGetValue(file, out var functions)) _turnings[file] = functions = RustReader.Read(File.ReadAllText(Path.Combine(Library, "..", "..", "..", "..", file)));
        var given = m.GetParameters();
        if (!functions.TryGetValue(_table.Members.GetValueOrDefault(AbiBinder.KeyOf(owner, m.Name, given)) ?? AbiModel.Snake(m.Name), out var function) || function.Parameters.Length != given.Length) return null;
        var names = function.Parameters.Zip(given).ToDictionary(static pair => pair.First, static pair => pair.Second, StringComparer.Ordinal);
        return Turn(Within(functions, function.Body), m.ReturnType, new(names, _plain.Exception(m))) is { } body ? $"=> {body};" : null;
    }

    [GeneratedRegex(@"\{(\w+)[^}]*\}")] private static partial Regex Placed();

    private sealed record Turner(Dictionary<string, ParameterInfo> Names, string? Refusal);

    /// <summary>An expression with the functions of its file in their places.</summary>
    private static Tree Within(Dictionary<string, Turning> functions, Tree e)
    {
        var parts = e.Parts.Select(p => Within(functions, p)).ToArray();
        if (e.Op == "or_fail") return Failing(parts[0], parts[1]);
        if (e.Op == "?" && parts[0] is { Op: "bool" } known) return parts[known.Text == "true" ? 1 : 2];
        return e.Op == "call" && functions.TryGetValue(e.Text, out var called) && called.Parameters.Length == parts.Length ? Within(functions, With(called.Body, called.Parameters.Zip(parts).ToDictionary(static p => p.First, static p => p.Second, StringComparer.Ordinal)))
            : e with { Parts = parts };
    }

    private static Tree With(Tree e, Dictionary<string, Tree> given) => e.Op == Tree.Name && given.TryGetValue(e.Text, out var value) ? value : e with { Parts = [.. e.Parts.Select(p => With(p, given))] };

    /// <summary>What there is of an optional value, or the failure where there is none.</summary>
    private static Tree Failing(Tree e, Tree failure) => e.Op switch
    {
        "none" => failure,
        "some" => e.Parts[0],
        "match" => e with { Parts = [e.Parts[0], .. e.Parts.Skip(1).Select(arm => arm with { Parts = [.. arm.Parts.SkipLast(1), Failing(arm.Parts[^1], failure)] })] },
        _ => e with { Op = "none" },
    };

    /// <summary>An expression in C# where a value of <paramref name="wanted"/> is, or null for one that has no form.</summary>
    private string? Turn(Tree e, Type wanted, Turner given)
    {
        if (e.Op != "match" && wanted.IsConstructedGenericType && wanted.GetGenericTypeDefinition().FullName == "System.Nullable`1") return e.Op == "none" ? "null" : Turn(e.Op == "some" ? e.Parts[0] : e, wanted.GenericTypeArguments[0], given);
        switch (e.Op)
        {
            case Tree.Name when given.Names.TryGetValue(e.Text, out var known): return known.ParameterType == wanted ? Esc(known.Name!) : null;
            case "path": return Constant(wanted, e.Text);
            case "number" or "bool": return e.Text == "0.0" ? "0" : e.Text.EndsWith(".0", StringComparison.Ordinal) ? e.Text[..^2] : e.Text;
            case "fail":
                var words = Placed().Replace(e.Text, found => "{" + Esc(given.Names[found.Groups[1].Value].Name!) + "}");
                return $"throw new global::System.{given.Refusal ?? "ArgumentException"}($\"{words}\")";
            case "as" or "." or "-" or "+": return Number(e, given) is { } number ? number.Type == wanted.FullName ? number.Text : $"({FormatType(wanted)}){(e.Op is "-" or "+" ? $"({number.Text})" : number.Text)}" : null;
            case "?": return Truth(e.Parts[0], given) is { } test && Turn(e.Parts[1], wanted, given) is { } yes && Turn(e.Parts[2], wanted, given) is { } no ? $"{test} ? {yes} : {no}" : null;
            case "call":
                // Another function that makes one may take the parts in another order.
                if (e.Parts.Length > 0 && e.Text[(e.Text.LastIndexOf(':') + 1)..] is not ("new" or "new_all" or "from" or "col_major")) return null;
                foreach (var made in wanted.GetConstructors().Where(c => c.GetParameters().Length == e.Parts.Length))
                    if (e.Parts.Zip(made.GetParameters()).Select(pair => Turn(pair.First, pair.Second.ParameterType, given)).ToArray() is var values && values.All(static value => value != null)) return $"new {FormatType(wanted)}({string.Join(", ", values)})";
                return e.Parts.Length == 0 ? Constant(wanted, e.Text) : null;
            case "match" when e.Parts[0].Op == Tree.Name && given.Names.TryGetValue(e.Parts[0].Text, out var over): return Chosen(e, over, wanted, given);
            default: return null;
        }
    }

    private string? Truth(Tree e, Turner given) => e.Op == Tree.Name && given.Names.TryGetValue(e.Text, out var known) && known.ParameterType.FullName == "System.Boolean" ? Esc(known.Name!) : null;

    /// <summary>What is chosen by the member of an enumeration, or by the value of a type that has names for some.</summary>
    private string? Chosen(Tree e, ParameterInfo over, Type wanted, Turner given)
    {
        var (name, of) = (Esc(over.Name!), over.ParameterType);
        var arms = new List<string>();
        bool isClosed = false;
        foreach (var arm in e.Parts.Skip(1))
        {
            if (Turn(arm.Parts[^1], wanted, given) is not { } value) return null;
            var tested = arm.Parts.SkipLast(1).Select(p => p.Op == "_" ? "_" : Constant(of, p.Text)).ToArray();
            if (tested.Contains(null)) return null;
            isClosed = tested.Contains("_");
            arms.Add(of.IsEnum ? $"{string.Join(" or ", tested)} => {value}" : isClosed ? value : $"{string.Join(" || ", tested.Select(one => $"{name} == {one}"))} ? {value} : ");
        }
        if (of.IsEnum) return $"{name} switch {{ {string.Join(", ", arms)}{(isClosed ? "" : $", _ => {Unnamed(name, of, given.Refusal)}")} }}";
        // The first value says the type of all where the last one is none.
        return isClosed ? string.Concat(arms) : null;
    }

    /// <summary>What a number that is no member of an enumeration is refused with.</summary>
    private static string Unnamed(string name, Type of, string? refusal) => refusal is null or "ArgumentOutOfRangeException" ? $"throw new global::System.ArgumentOutOfRangeException(nameof({name}), {name}, null)"
        : $"throw new global::System.{refusal}($\"Unknown {AbiModel.Snake(of.Name).Replace('_', ' ')}: {{{name}}}\")";

    /// <summary>The member of an enumeration, or the value a type has a name for, by the name of FerroUI.</summary>
    private string? Constant(Type of, string path)
    {
        var name = path[(path.LastIndexOf(':') + 1)..].Replace("_", "", StringComparison.Ordinal);
        const BindingFlags Named = BindingFlags.Public | BindingFlags.Static | BindingFlags.DeclaredOnly;
        // Values that have a class for their names.
        foreach (var home in new[] { of, of.Assembly.GetType(of.FullName + "s") }.OfType<Type>())
            if (home.GetMembers(Named).FirstOrDefault(one => one is FieldInfo { FieldType: var held } && held == of && one.Name.Equals(name, StringComparison.OrdinalIgnoreCase) || one is PropertyInfo { PropertyType: var given } && given == of && one.Name.Equals(name, StringComparison.OrdinalIgnoreCase)) is { } found)
                return $"{FormatType(home)}.{Esc(found.Name)}";
        return null;
    }

    /// <summary>A number with its type: a field of a value, one cast, or what is between two.</summary>
    private (string Text, string Type)? Number(Tree e, Turner given)
    {
        switch (e.Op)
        {
            case "." when e.Parts[0].Op == Tree.Name && given.Names.TryGetValue(e.Parts[0].Text, out var of):
                return of.ParameterType.GetProperties(BindingFlags.Public | BindingFlags.Instance).FirstOrDefault(p => p.GetIndexParameters().Length == 0 && AbiModel.Snake(p.Name) == e.Text) is { } read ? ($"{Esc(of.Name!)}.{Esc(read.Name)}", read.PropertyType.FullName!) : null;
            case "as":
                (string Name, string Type)? type = e.Text switch { "f32" => ("float", "System.Single"), "f64" => ("double", "System.Double"), "i32" => ("int", "System.Int32"), _ => null };
                if (type is not { } to || Number(e.Parts[0], given) is not { } cast) return null;
                return ($"({to.Name})" + (e.Parts[0].Op is "-" or "+" ? $"({cast.Text})" : cast.Text), to.Type);
            case "-" or "+": return Number(e.Parts[0], given) is { } left && Number(e.Parts[1], given) is { } right && left.Type == right.Type ? ($"{left.Text} {e.Op} {right.Text}", left.Type) : null;
            default: return null;
        }
    }

    /// <summary>Reads the functions of a Rust file that are one expression.</summary>
    private sealed partial class RustReader
    {
        private readonly string[] _words;
        private int _at;

        private RustReader(string text) => _words = [.. Word().Matches(text).Select(static found => found.Value)];

        public static Dictionary<string, Turning> Read(string source)
        {
            var functions = new Dictionary<string, Turning>(StringComparer.Ordinal);
            foreach (Match found in Function().Matches(source))
            {
                var parameters = found.Groups["given"].Value.Split(',', StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries).Select(static p => p[..p.IndexOf(':')]).ToArray();
                // The names of the types are those of the constants, whatever a function calls them.
                var reader = new RustReader(Comment().Replace(found.Groups["body"].Value, ""));
                if (reader.Expression() is { } body && reader._at == reader._words.Length) functions[found.Groups["name"].Value] = new(parameters, body);
            }
            return functions;
        }

        [GeneratedRegex(@"^pub fn (?<name>\w+)\((?<given>[^)]*)\) -> [^{]+\{(?<body>.*?)^\}", RegexOptions.Multiline | RegexOptions.Singleline)] private static partial Regex Function();
        [GeneratedRegex(@"//[^\n]*|^\s*use [^;]*;", RegexOptions.Multiline)] private static partial Regex Comment();
        [GeneratedRegex(@"""[^""]*""|\w+!|[A-Za-z_]\w*(?:::\w+)*|\d+\.\d+|\d+|=>|\|\||\S")] private static partial Regex Word();

        private string Next => _at < _words.Length ? _words[_at] : "";
        private bool Takes(string word) => Next == word && _at++ >= 0;

        private Tree? Expression()
        {
            if (Value() is not { } value) return null;
            while (Next is "-" or "+" or "as" or ".")
            {
                var op = _words[_at++];
                if (op == "as") value = new("as", [value], _words[_at++]);
                else if (op != ".") { if (Value() is not { } right) return null; value = new(op, [value, right]); }
                else
                {
                    var name = _words[_at++];
                    // What is asked of a value is a property of it.
                    if (!Takes("(")) value = new(".", [value], name);
                    else if (Takes(")")) value = new(".", [value], name);
                    else if (name != "unwrap_or_else" || !Takes("||") || Value() is not { } failure || !Takes(")")) return null;
                    else value = new("or_fail", [value, failure]);
                }
            }
            return value;
        }

        /// <summary>The expression between braces.</summary>
        private Tree? Block() => Takes("{") && Expression() is { } value && Takes("}") ? value : null;

        private Tree? Value()
        {
            if (Next == "{") return Block();
            if (Takes("(")) return Expression() is { } inner && Takes(")") ? inner : null;
            if (Takes("&") || Next.Length == 0) return null;
            var word = _words[_at++];
            switch (word)
            {
                case "match": return Choice();
                case "if": return Expression() is { } test && Block() is { } yes && Takes("else") && Block() is { } no ? new("?", [test, yes, no]) : null;
                case "None": return new("none", []);
                case "true" or "false": return new("bool", [], word);
                case "panic!": return Takes("(") && _words[_at++] is ['"', ..] text && Takes(")") ? new("fail", [], text[1..^1]) : null;
            }
            if (char.IsDigit(word[0])) return new("number", [], word);
            if (!char.IsLetter(word[0])) return null;
            if (!Takes("(")) return new(word.Contains(':', StringComparison.Ordinal) ? "path" : Tree.Name, [], word);
            var parts = new List<Tree>();
            // A list is the values it has.
            bool isList = Takes("&") && Takes("[");
            while (Next is not (")" or "]"))
            {
                if (Expression() is not { } part) return null;
                parts.Add(part);
                if (!Takes(",") && Next is not (")" or "]")) return null;
            }
            if (isList && !Takes("]") || !Takes(")")) return null;
            return word == "Some" ? new("some", [.. parts]) : new("call", [.. parts], word);
        }

        /// <summary>The value that is looked at, and an arm with its patterns and what it gives for each.</summary>
        private Tree? Choice()
        {
            if (Value() is not { } over || !Takes("{")) return null;
            var parts = new List<Tree> { over };
            while (!Takes("}"))
            {
                var arm = new List<Tree>();
                do arm.Add(Next == "_" ? new("_", [], _words[_at++]) : new("path", [], _words[_at++]));
                while (Takes("|"));
                if (!Takes("=>") || Expression() is not { } value) return null;
                arm.Add(value);
                parts.Add(new("arm", [.. arm]));
                Takes(",");
            }
            return new("match", [.. parts]);
        }
    }
}
