using System;
using System.Collections.Generic;
using System.Linq;
using System.Reflection;
using System.Text;

namespace FerroUI.Avalonia.Generator;

/// <summary>An event of an object of FerroUI that has arguments: the function that subscribes to it says them as a number and a text (<c>Said</c> in the library),
/// of which the object of the arguments is made, and gets a number back: whether a handler cancelled it, or the number a handler may have changed.</summary>
internal sealed partial class ShimEmitter
{
    private string? Said(Type owner, EventInfo e, string type, string modifiers, string indent)
    {
        if (!(_table.Owned.Contains(owner.FullName!) || IsAvaloniaObject(owner)) || e.EventHandlerType!.GetMethod("Invoke") is not { } invoke || Binder?.Event(owner, e, AbiModel.Said) is not { } function) return null;
        var taken = invoke.GetParameters();
        bool hasSender = taken is [{ ParameterType.FullName: "System.Object" }, _];
        var arguments = (hasSender ? taken[1..] : taken).Select(static p => p.ParameterType).ToArray();
        var made = arguments.Select(SaidAs).ToArray();
        if (made.Contains(null)) throw new InvalidOperationException($"{owner.FullName}.{e.Name}: nobody knows how a number and a text say its arguments");
        var names = arguments.Select(static (_, i) => $"said{i}").ToArray();
        // What a handler can say goes back.
        var gives = "0";
        for (int i = 0; i < arguments.Length; i++)
            if (arguments[i].GetProperty("Cancel") is { PropertyType.FullName: "System.Boolean" }) gives = $"{names[i]}.Cancel ? 1 : 0";
            else if (arguments[i].GetProperties().FirstOrDefault(static p => p.PropertyType.FullName == "System.Int32" && p.GetSetMethod() != null) is { } number) gives = $"{names[i]}.{number.Name}";
        var none = gives.Contains('?') || gives == "0" ? "0" : "number";
        string held = $"_{char.ToLowerInvariant(e.Name[0])}{e.Name[1..]}", inner = indent + "    ";
        return new StringBuilder()
            .AppendLine($"{indent}private {type} {held}Handlers;")
            .AppendLine($"{indent}private global::FerroUI.Avalonia.Interop.FerroEvent {held};")
            .AppendLine($"{indent}{modifiers} unsafe event {type} {Esc(e.Name)} {{ add {{ {held}Handlers += value; if ({held} is null) global::FerroUI.Avalonia.Interop.FerroEvent.OfArguments(ref {held}, this, FerroHandle, &FerroAbi.{function}).Said += Say{e.Name}; }} remove => {held}Handlers -= value; }}")
            .AppendLine($"{indent}private long Say{e.Name}(long number, string text)").AppendLine($"{indent}{{")
            .AppendLine($"{inner}if ({held}Handlers is not {{ }} handlers) return {none};")
            .Append(string.Concat(made.Select((one, i) => $"{inner}var {names[i]} = {one};{Environment.NewLine}")))
            .AppendLine($"{inner}handlers({string.Join(", ", hasSender ? names.Prepend("this") : names)});")
            .AppendLine($"{inner}return {gives};").AppendLine($"{indent}}}").ToString();
    }

    /// <summary>A value that is a number or a text, or an object made of one of each: by its constructor, and by a property only who makes it sets.</summary>
    private string? SaidAs(Type t)
    {
        if (t.FullName == "System.EventArgs") return "global::System.EventArgs.Empty";
        if (OfText(t) is { } text) return text;
        if (OfNumber(t) is { } number) return number;
        var ways = t.GetConstructors(BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance).Where(static c => !c.IsPrivate).Select(static c => c.GetParameters().Select(static p => p.ParameterType).ToArray())
            .Where(ps => ps.All(p => OfText(p) != null || OfNumber(p) != null) && ps.Count(p => OfText(p) != null) <= 1 && ps.Count(p => OfNumber(p) != null) <= 1);
        if (ways.MaxBy(static ps => ps.Length) is not { } way) return null;
        var rest = way.Any(p => OfNumber(p) != null) ? null : t.GetProperties(BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance | BindingFlags.DeclaredOnly)
            .FirstOrDefault(p => OfNumber(p.PropertyType) != null && p.SetMethod?.ReturnParameter.GetRequiredCustomModifiers().Any(static m => m.Name == "IsExternalInit") == true);
        return $"new {FormatType(t)}({string.Join(", ", way.Select(p => OfText(p) ?? OfNumber(p)))}){(rest is null ? "" : $" {{ {rest.Name} = {OfNumber(rest.PropertyType)} }}")}";
    }

    /// <summary>A text, or several with a zero after each.</summary>
    private static string? OfText(Type t)
        => t.FullName == "System.String" ? "text" : t.IsArray && t.GetElementType()!.FullName == "System.String" || t.IsConstructedGenericType && t.GetGenericTypeDefinition().FullName is "System.Collections.Generic.IEnumerable`1" or "System.Collections.Generic.IReadOnlyList`1" && t.GenericTypeArguments[0].FullName == "System.String" ? "text.Split('\\0')[..^1]" : null;

    private string? OfNumber(Type t) => t.FullName switch { "System.Boolean" => "number != 0", "System.Int32" => "(int)number", "System.Int64" => "number", _ => t.IsEnum ? $"({FormatType(t)})number" : null };
}
