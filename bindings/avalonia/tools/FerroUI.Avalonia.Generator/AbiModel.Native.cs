using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.RegularExpressions;

namespace FerroUI.Avalonia.Generator;

/// <summary>The members of FerroUI the library of this package has functions for, as the C ABI has none yet (<c>native/src/members*.rs</c>). They are
/// written by the rules of the C ABI and bound as its functions are, before one of the same name.</summary>
internal sealed partial class AbiModel
{
    /// <summary>Where these functions are.</summary>
    public const string Own = "crate::members";
    /// <summary>The shape of a handle whose type only the function says.</summary>
    public const string AnyObject = "handle";

    /// <param name="crate">The path of the file in Rust: <see cref="Own"/>, or one that begins with it.</param>
    /// <param name="need">What the file is there with only, as `cfg` has it.</param>
    private void ReadNative(string text, string crate, string? need)
    {
        var types = TypesByName.Values.Select(static same => same.MinBy(static t => t.Path.Length)!).ToDictionary(static t => t, static t => Snake(t.Name) + "_");
        // A macro writes the same function for several types: `curves! { ferro_avalonia_… Type; }`.
        foreach (Match macro in MacroPattern().Matches(text))
            foreach (Match use in Regex.Matches(text, $@"^{macro.Groups[1].Value}! \{{(.*?)^\}}", RegexOptions.Multiline | RegexOptions.Singleline))
                foreach (Match one in Regex.Matches(use.Groups[1].Value, @"ferro_avalonia_\w+")) text += $"\nextern \"C\" fn {one.Value}({macro.Groups[2].Value}) -> FerroStatus {{";
        foreach (Match m in NativePattern().Matches(text))
        {
            string function = m.Groups[1].Value, name = m.Groups[2].Value;
            var declared = m.Groups[3].Value.Split(',', StringSplitOptions.TrimEntries | StringSplitOptions.RemoveEmptyEntries).Select(static p => p.Split(": ")).Select(static p => new AbiParameter(InC(p[1]), p[0])).ToArray();
            // A function that begins with no type of FerroUI is no member: `bridge.json` names it (`imports`).
            if (types.Where(t => name.StartsWith(t.Value, StringComparison.Ordinal)).Select(static t => t.Key).MaxBy(t => types[t].Length) is not { } type) continue;
            bool isOf = declared is [{ Name: "object" or "this" }, ..];
            var takes = new List<AbiValue>();
            int at = isOf ? 1 : 0;
            for (; at < declared.Length; at++)
            {
                var p = declared[at];
                bool isLong = at + 1 < declared.Length && declared[at + 1].Name is var next && (next == p.Name + "_count" || next == p.Name + "_length"), isOptional = p.Name.StartsWith("has_", StringComparison.Ordinal);
                // What the function writes comes last.
                if (!isLong && p.Type.EndsWith('*') && !p.Type.StartsWith("const ", StringComparison.Ordinal)) break;
                if (isLong || isOptional) at++;
                var given = isOptional ? declared[at].Name : p.Name;
                // A text or a list that need not be there has its length after it too.
                if (isOptional && at + 1 < declared.Length && (declared[at + 1].Name == given + "_length" || declared[at + 1].Name == given + "_count")) at++;
                takes.Add(new(Named(given), isOptional ? "option<>" : p.Type == "FerroHandle" ? AnyObject : p.Type));
            }
            Functions[function] = declared;
            CrateOf[function] = crate;
            if (need != null) NeedOf[function] = need;
            if (!Members.TryGetValue(type.Path, out var members)) Members[type.Path] = members = [];
            members.Insert(0, new AbiItem(isOf ? "method" : name[types[type].Length..].StartsWith("new", StringComparison.Ordinal) ? "constructor" : "static_method", Named(name[types[type].Length..]), type.Path, function, function, isOf ? "&self" : null, [.. takes], at < declared.Length && declared[at].Type == "FerroHandle*" ? "option<handle>" : ""));
        }
    }

    /// <summary>A type of a function in Rust as the headers of C write it.</summary>
    private static string InC(string rust)
        => rust.StartsWith("*mut ", StringComparison.Ordinal) ? InC(rust["*mut ".Length..]) + "*" : rust.StartsWith("*const ", StringComparison.Ordinal) ? $"const {InC(rust["*const ".Length..])}*"
            : rust switch { "f64" => "double", "f32" => "float", "isize" => "intptr_t", "c_char" => "char", "c_void" => "void", "Handler" => "callback", _ when rust.Length <= 3 && char.IsDigit(rust[^1]) => $"{(rust[0] == 'u' ? "u" : "")}int{rust[1..]}_t", _ => rust };

    [GeneratedRegex(@"^macro_rules! (\w+) \{(?:(?!^\}).)*? fn \$function\(([^)]*)\) -> FerroStatus \{", RegexOptions.Multiline | RegexOptions.Singleline)] private static partial Regex MacroPattern();
    [GeneratedRegex(@"^#\[repr\(C\)\]\n(?:#\[[^\n]*\]\n)*pub struct (Ferro\w+) \{\n(.*?)^\}", RegexOptions.Multiline | RegexOptions.Singleline)] private static partial Regex SentStruct();
    [GeneratedRegex(@"^    pub (\w+): (\w+),$", RegexOptions.Multiline)] private static partial Regex SentField();
    [GeneratedRegex(@"extern ""C"" fn (ferro_avalonia_(\w+))\(([^)]*)\) -> FerroStatus \{")] private static partial Regex NativePattern();
}
