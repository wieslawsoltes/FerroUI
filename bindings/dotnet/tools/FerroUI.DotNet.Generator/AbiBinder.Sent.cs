using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Text.RegularExpressions;

namespace FerroUI.DotNet.Generator;

/// <summary>What FerroUI is told of an object it has none for: a struct of the library with the values of its properties (<c>sent</c>), or a line of
/// words (<c>words</c>).</summary>
internal sealed partial class AbiBinder
{
    /// <summary>The members that give the properties of an object to FerroUI. A field of the struct has the name of its property, and one without a
    /// property is filled by who sends it.</summary>
    public IEnumerable<string> SentMembers(Type owner)
    {
        const string Interop = "global::FerroUI.DotNet.Interop.";
        if (table.Sent.TryGetValue(owner.FullName ?? "", out var name))
        {
            var fields = model.Sent.GetValueOrDefault(name) ?? throw new InvalidDataException($"{owner.FullName}: the library has no struct {name}");
            var given = fields.Select(field => (Field: string.Concat(field.Name.Split('_').Select(static part => char.ToUpperInvariant(part[0]) + part[1..])), Value: PropertyOf(owner, field.Name) is { } p ? Sent(p.PropertyType, p.Name, field.Type) : null)).Where(static field => field.Value != null);
            yield return $"internal {Interop}{name} Sent => new() {{ {string.Join(", ", given.Select(static field => $"{field.Field} = {field.Value}"))} }};";
        }
        if (table.Words.TryGetValue(owner.FullName ?? "", out var words))
        {
            // A word that is the name of a property is its value.
            var text = Property().Replace(words, m => PropertyOf(owner, AbiModel.Snake(m.Value)) is { } p ? "{" + Word(p.PropertyType, p.Name) + "}" : m.Value);
            yield return $"string {Interop}IFerroWords.Words => {(text.Length == 0 ? "GetType().Name" : $"string.Create(global::System.Globalization.CultureInfo.InvariantCulture, $\"{text}\")")};";
        }
    }

    /// <summary>What the class of an object that is told in words has for them.</summary>
    public string? WordsBase(Type owner) => table.Words.ContainsKey(owner.FullName ?? "") ? "global::FerroUI.DotNet.Interop.IFerroWords" : null;

    private static PropertyInfo? PropertyOf(Type owner, string snake)
        => owner.GetProperties(BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance).FirstOrDefault(p => p.GetMethod is { IsPrivate: false } && AbiModel.Snake(p.Name) == snake);

    /// <summary>A value as a field of a struct has it.</summary>
    private string Sent(Type t, string e, string field) => field switch
    {
        "FerroPaint" => $"global::{Profile.Source.Namespace("Media.NativeMedia")}.Paint({e})",
        "FerroHandle" => $"global::{Profile.Source.Namespace("Media.NativeMedia")}.HandleOf({e})",
        _ when table.Sent.GetValueOrDefault(t.FullName ?? "") == field => e + ".Sent",
        "f64" => e,
        "i64" when t.FullName == "System.TimeSpan" => e + ".Ticks",
        "i32" or "i64" => t.FullName == "System.Boolean" ? $"{e} ? 1 : 0" : t.IsEnum ? $"({(field == "i32" ? "int" : "long")}){e}" : e,
        _ => throw new InvalidDataException($"{t.FullName} {e} is not sent as {field}"),
    };

    /// <summary>A value as a word: a number, that of an enumeration, the milliseconds of a time, or the words of another object. Those of a list are a line each.</summary>
    private string Word(Type t, string e)
        => t.IsEnum ? $"(int){e}" : t.FullName == "System.TimeSpan" ? e + ".TotalMilliseconds" : t.IsPrimitive || Nullable(t) != null ? e
            : t.GetInterface("IEnumerable") != null ? $"(string.Join('\\n', global::System.Linq.Enumerable.Select({e}, global::{Profile.Source.Namespace("Animation.OwnTransitions")}.WordsOf)))" : $"(global::{Profile.Source.Namespace("Animation.OwnTransitions")}.WordsOf({e}))";

    [GeneratedRegex(@"\b[A-Z]\w*")] private static partial Regex Property();
}
