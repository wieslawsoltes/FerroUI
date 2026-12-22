using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Text;

namespace FerroUI.Avalonia.Generator;

/// <summary>The classes of `services` in `bind.json`: each has the members of an interface, and a member asks FerroUI by its number (`FerroAsks`, in
/// `managed_services.rs`). What it takes goes as texts, options with their properties in the order of the names, and what it gives is read from the
/// answer by its type.</summary>
internal sealed partial class ShimEmitter
{
    private const string Interop = "global::FerroUI.Avalonia.Interop";
    private const string Storage = "Avalonia.Platform.Storage";

    private static PropertyInfo[] PropertiesOf(Type of) => [.. of.GetProperties(BindingFlags.Public | BindingFlags.Instance).OrderBy(static p => p.Name, StringComparer.Ordinal)];
    private static bool IsOf(Type t, string generic) => t.IsGenericType && t.GetGenericTypeDefinition().FullName == generic;
    private static Type? ItemsOf(Type t) => IsOf(t, "System.Collections.Generic.IReadOnlyList`1") || IsOf(t, "System.Collections.Generic.IAsyncEnumerable`1") ? t.GenericTypeArguments[0] : null;
    private static bool IsStored(Type t) => t.IsInterface && t.Namespace == Storage;

    /// <summary>Writes the class of an interface. One of a path is an item of a folder; any other asks for a window.</summary>
    private void EmitService(StringBuilder sb, Type t, string said, string indent)
    {
        var (name, isItem) = (said.Split(' ')[0], said.EndsWith(" path", StringComparison.Ordinal));
        string inner = indent + "    ", key = $"{t.Namespace}.{name}", takes = isItem ? "string path" : "global::System.Func<ulong> of";
        sb.AppendLine($"{indent}internal sealed partial class {name}({takes}) : global::{Storage}.FerroAsked({(isItem ? $"static () => {(t.Name.EndsWith("Folder", StringComparison.Ordinal) ? 1 : 0)}, path" : "of")}), {FormatType(t)}").AppendLine($"{indent}{{");
        foreach (var m in t.GetInterfaces().Prepend(t).SelectMany(static of => of.GetMethods(BindingFlags.Public | BindingFlags.Instance)).OrderBy(static m => m.Name, StringComparer.Ordinal))
        {
            if (_kernel.ExplicitMembers.Any(known => known.StartsWith($"{key}::M:{m.Name}`", StringComparison.Ordinal))) continue;
            var does = Binder!.Net(m.DeclaringType!, m) ?? (m.ReturnType.FullName == "System.Void" ? "{ }" : Service(m, isItem));
            var property = m.IsSpecialName ? m.DeclaringType!.GetProperty(m.Name["get_".Length..]) : null;
            sb.AppendLine(property is null ? $"{inner}public {TypeOf(m.ReturnParameter)} {m.Name}({FormatParameters(m.GetParameters(), includeDefaults: false)}) {does}" : $"{inner}public {TypeOf(property)} {property.Name} {does}");
        }
        sb.AppendLine($"{indent}}}");
    }

    private string Service(MethodInfo m, bool isItem)
    {
        var asked = (m.IsSpecialName ? m.Name["get_".Length..] : m.Name).Replace("WithResult", "").Replace("Async", "");
        bool isLater = m.ReturnType.FullName?.StartsWith("System.Threading.Tasks.Task", StringComparison.Ordinal) == true;
        var type = !isLater ? m.ReturnType : m.ReturnType.IsGenericType ? m.ReturnType.GenericTypeArguments[0] : null;
        var written = TypeOf(m.ReturnParameter);
        written = type is null ? "bool" : isLater ? written[(written.IndexOf('<') + 1)..^1] : written;
        var given = m.GetParameters();
        var isStream = IsOf(m.ReturnType, "System.Collections.Generic.IAsyncEnumerable`1");
        if (isStream) written = $"global::System.Collections.Generic.IEnumerable<{written[(written.IndexOf('<') + 1)..^1]}>";
        var read = type is null ? "static _ => true" : Reads(type, given);
        var texts = given.SelectMany(p => Said(p.ParameterType, TypeOf(p).EndsWith('?') || isItem && IsStored(p.ParameterType) ? Esc(p.Name!) : $"{Interop}.FerroBound.NotNull({Esc(p.Name!)})", Esc(p.Name!), null));
        var call = $"{(isLater ? "Ask" : "Now")}<{written}>({Interop}.FerroAsks.{asked}, {read}, [{string.Join(", ", texts)}])";
        return isStream ? $"=> global::System.Linq.AsyncEnumerable.ToAsyncEnumerable({call});" : $"=> {call};";
    }

    /// <summary>What a value is as texts. <paramref name="first"/> is the value where it is read first, and <paramref name="in"/> the object it is a
    /// property of: one that is chosen from a list of the object goes as its place there.</summary>
    private IEnumerable<string> Said(Type t, string first, string again, (Type Type, string Name)? @in)
    {
        if (@in is { } owner && PropertiesOf(owner.Type).FirstOrDefault(p => ItemsOf(p.PropertyType) == t) is { } among) return [$"PlaceOf({owner.Name}.{among.Name}, {first})"];
        if (t.FullName == "System.String") return [first];
        if (t.IsValueType) return [t.IsEnum ? $"((int){first}).ToString()" : $"{first}{(IsOf(t, "System.Nullable`1") ? "?" : "")}.ToString()"];
        if (t.FullName == "System.Uri") return [$"{first}.IsAbsoluteUri ? {again}.AbsoluteUri : null"];
        if (IsStored(t)) return [$"{first}{(first == again ? "?" : "")}.TryGetLocalPath()"];
        if (t.FullName == "Avalonia.Input.IAsyncDataTransfer") return [$"{again} is null ? null : global::Avalonia.Input.FerroData.Given({again})"];
        if (ItemsOf(t) is { } item) return [$".. List({first}, static item => [{string.Join(", ", Said(item, "item", "item", null))}])"];
        if (t.Namespace == Storage) return PropertiesOf(t).SelectMany((p, at) => Said(p.PropertyType, $"{(at == 0 ? first : again)}.{p.Name}", $"{again}.{p.Name}", (t, again)));
        throw new InvalidDataException($"services: nobody knows how a {t.FullName} goes to FerroUI");
    }

    /// <summary>What reads a value of a type from the answer.</summary>
    private string Reads(Type t, ParameterInfo[] given)
    {
        string? One(Type of) => of.FullName == "System.Boolean" ? "answer.Value != 0" : of.FullName == "System.String" ? "answer.Text!" : of.FullName == "System.Uri" ? "new(answer.Text!, global::System.UriKind.RelativeOrAbsolute)"
            : of.FullName == "Avalonia.Input.IAsyncDataTransfer" ? "global::Avalonia.Input.FerroData.Of(answer)" : ItemsOf(of) is { } item ? $"answer.All<{FormatType(item)}>()" : IsStored(of) ? $"answer.Item as {FormatType(of)}" : null;
        if (One(t) is { } plain) return $"static answer => {plain}";
        // A result with a type of files has the one that was chosen among those of the options, whose number the answer is.
        if (given is [var options] && PropertiesOf(t).Where(static p => p.SetMethod != null).ToArray() is { Length: > 0 } set)
            return $"answer => new() {{ {string.Join(", ", set.Select(p => $"{p.Name} = {One(p.PropertyType) ?? $"answer.One({Esc(options.Name!)}.{PropertiesOf(options.ParameterType).First(list => ItemsOf(list.PropertyType) == p.PropertyType).Name})"}"))} }}";
        // Any other is made of a number for each parameter of its constructor, or is empty.
        var made = t.GetConstructors().MaxBy(static c => c.GetParameters().Length)!.GetParameters();
        string Number(ParameterInfo p)
        {
            var of = p.ParameterType.GenericTypeArguments.FirstOrDefault() ?? p.ParameterType;
            return of.FullName == "System.DateTimeOffset" ? $"new global::System.DateTimeOffset(long.Parse({Esc(p.Name!)}), default)" : $"{FormatType(of)}.Parse({Esc(p.Name!)})";
        }
        return $"static answer => answer.Texts is [{string.Join(", ", made.Select(static p => $"var {Esc(p.Name!)}"))}] ? new({string.Join(", ", made.Select(Number))}) : new()";
    }
}
