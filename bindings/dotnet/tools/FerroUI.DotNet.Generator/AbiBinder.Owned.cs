using System;
using System.Collections.Generic;
using System.Linq;
using System.Reflection;

namespace FerroUI.DotNet.Generator;

/// <summary>The types whose instances own a handle of FerroUI, and the lists a call takes and gives.</summary>
internal sealed partial class AbiBinder
{
    /// <summary>Whether each instance of a type owns a handle.</summary>
    public bool IsOwned(Type t) => table.Owned.Contains(t.FullName ?? "") && FormOf(t).Form == Form.Owned;

    /// <summary>Whether FerroUI gives back the object .NET has for one of a class (<c>known</c>).</summary>
    public bool IsKnown(Type t)
    {
        for (var of = IsOwned(t) ? t : null; of != null; of = of.BaseType) if (table.Known.Contains(of.FullName ?? "")) return true;
        return false;
    }

    /// <summary>The class that finds the known objects of an assembly: the first of `known` that is in it.</summary>
    private string? KnownBase(Type t) => table.Known.FirstOrDefault(name => t.Assembly.GetType(name) != null);

    /// <summary>What a new object of a class owns: the handle, and one that is known is the one of it from then on.</summary>
    private string Owning(Type t, string handle) => IsKnown(t) ? $"global::FerroUI.DotNet.Interop.FerroKnown.Own({handle}, this)" : $"new({handle})";

    /// <summary>The object .NET set last for a property, while its getter is written.</summary>
    private string? _given;

    /// <summary>Whether a property of a known object has a value of .NET FerroUI finds the object of, as a brush: the object keeps it.</summary>
    private bool IsGiven(Type owner, PropertyInfo p) => p.GetSetMethod() != null && table.Handles.ContainsKey(p.PropertyType.FullName ?? "") && IsKnown(owner);

    /// <summary>Where an object keeps what a property gives: those of the classes above it come first, as they do not know the others.</summary>
    private int PlaceOf(Type owner, PropertyInfo p)
        => owner.GetProperties().Where(o => o.GetIndexParameters().Length == 0 && IsKept(o.PropertyType)).OrderBy(static o => Depth(o.DeclaringType!)).ThenBy(static o => o.Name, StringComparer.Ordinal).Select(static o => o.Name).ToList().IndexOf(p.Name);

    private static int Depth(Type t) => t.BaseType is { } above ? 1 + Depth(above) : 0;

    /// <summary>Whether FerroUI never changes a value of a type: what it gives once can be kept.</summary>
    private bool IsImmutable(AbiType type) => type.Kind == "struct" && (model.Members.GetValueOrDefault(type.Path) ?? []).All(static i => i.Receiver != "&mut self" && !i.Name.StartsWith("set_", StringComparison.Ordinal));

    /// <summary>What an owned type has beside its public members: the handle, the constructor that takes one, and for a struct the value of one that nobody made.</summary>
    public IEnumerable<string> OwnedMembers(Type owner, string name)
    {
        if (FormOf(owner).Form == Form.Inline)
        {
            yield return $"internal struct Held {{ {string.Concat(Fields(owner).Select(static f => $"internal {f.Type} {f.Name["_held.".Length..]}; "))}}}";
            yield return "internal readonly Held _held;";
            yield return $"internal {name}(Held held) {{ _held = held; }}";
            yield break;
        }
        if (IsStatic(owner)) yield break;
        if (Following(owner) is { } of)
        {
            foreach (var member in FollowingMembers(owner, name, of)) yield return member;
            yield break;
        }
        // The class above it has the handle.
        if (owner.BaseType is { } above && IsOwned(above))
        {
            yield return $"internal {name}(ulong ferro) : base(ferro) {{ }}";
            if (IsMadeBelow(owner)) yield return $"internal {name}(global::FerroUI.DotNet.Interop.FerroOwned? ferro) : base(ferro) {{ }}";
            if (IsKeyed(owner)) yield return $"private string[] ReadKeys() {Bind(owner, ["keys"], false, [], typeof(IReadOnlyList<string>), []) ?? throw new InvalidOperationException($"{owner.FullName} has no keys: {Why}")}";
            yield break;
        }
        bool isDescribed = IsDescribed(owner);
        yield return $"internal {(owner.IsValueType ? "readonly " : "")}global::FerroUI.DotNet.Interop.FerroOwned{(isDescribed ? "?" : "")} _ferro;";
        yield return $"internal {name}(ulong ferro) {{ _ferro = {Owning(owner, "ferro")}; }}";
        if (IsMadeBelow(owner)) yield return $"internal {name}(global::FerroUI.DotNet.Interop.FerroOwned? ferro) {{ _ferro = ferro!; }}";
        if (KnownBase(owner) == owner.FullName)
        {
            // The class has the number the library has for its name.
            var classes = model.Known.Select(known => (known.Number, Class: owner.Assembly.GetTypes().FirstOrDefault(t => t.Name == known.Name && !t.IsAbstract && IsKnown(t)))).Where(static one => one.Class != null);
            yield return "/// <summary>The object of a handle, which this takes: the one .NET has, or a new one.</summary>";
            yield return $"internal static object? Of(ulong handle) => global::FerroUI.DotNet.Interop.FerroKnown.Of(handle, static (number, handle) => number switch {{ {string.Concat(classes.Select(one => $"{one.Number} => new {format(one.Class!)}(handle), "))}_ => null }});";
        }
        yield return "ulong global::FerroUI.DotNet.Interop.IFerroOwned.FerroHandle => FerroHandle;";
        if (isDescribed)
        {
            yield return "internal ulong FerroHandle => (_ferro ?? Made()).Handle;";
            foreach (var member in DescribedMembers(owner)) yield return member;
            yield break;
        }
        if (ItemsOf(owner) is { } item)
        {
            var list = format(item) + "[]";
            yield return $"private {list} ReadItems() {Bind(owner, [table.Members[KeyOf(owner, "GetEnumerator", [])]], false, [], item.MakeArrayType(), []) ?? throw new InvalidOperationException($"{owner.FullName} has no items: {Why}")}";
            yield return $"private {list} Items => _ferro.Kept({Set - 1}) is {list} known ? known : _ferro.Keep({Set - 1}, ReadItems());";
        }
        if (!owner.IsValueType) { yield return "internal ulong FerroHandle => _ferro.Handle;"; yield break; }
        if (model.Members.GetValueOrDefault(FormOf(owner).Type!.Path)?.FirstOrDefault(static i => i.Name == "value_default" && i.Function != null) is not { } none) { yield return "internal ulong FerroHandle => _ferro.Handle;"; yield break; }
        Used.Add(none.Function!);
        yield return "[global::System.ThreadStatic] private static global::FerroUI.DotNet.Interop.FerroOwned t_none;";
        yield return $"private static global::FerroUI.DotNet.Interop.FerroOwned None() {{ ulong none; FerroAbi.Check(FerroAbi.{none.Function}(&none)); return t_none = new(none); }}";
        yield return "private global::FerroUI.DotNet.Interop.FerroOwned Ferro => _ferro ?? t_none ?? None();";
        yield return "internal ulong FerroHandle => Ferro.Handle;";
    }

    /// <summary>What a constructor gives that of the class above, where it makes the owner itself.</summary>
    public const string NoOwner = "(global::FerroUI.DotNet.Interop.FerroOwned?)null";

    /// <summary>Whether an owned class has one below it in its assembly, which makes the object of both.</summary>
    public bool IsMadeBelow(Type owner) => IsOwned(owner) && Following(owner) is null && owner.Assembly.GetTypes().Any(t => t.BaseType == owner && IsOwned(t));

    private readonly Dictionary<Type, HashSet<string>> _factsOf = [];

    /// <summary>What a function that makes an object gives beside the handle is named by it and the property of the object that is that value.</summary>
    private const string Fact = "own_";

    /// <summary>The values that come with the objects of a class, or of one below it: properties, by their names in Rust, that never change. The object has them
    /// from then on.</summary>
    private HashSet<string> FactsOf(Type owner)
    {
        if (_factsOf.TryGetValue(owner, out var known)) return known;
        var make = owner.Assembly.GetTypes().Where(t => owner.IsAssignableFrom(t) && IsOwned(t)).SelectMany(t => model.Members.GetValueOrDefault(FormOf(t).Type!.Path) ?? []).Where(i => i.Kind == "constructor" && IsOwn(i));
        return _factsOf[owner] = [.. make.SelectMany(i => model.Functions[i.Function!].SkipWhile(static p => p.Type != "FerroHandle*").Skip(1)).Select(static p => p.Name[Fact.Length..])];
    }

    /// <summary>The type of the values of a list that is one object of FerroUI: they cross once, by the function its enumerator is of
    /// (<c>members</c>).</summary>
    private Type? ItemsOf(Type owner)
        => IsOwned(owner) && table.Members.ContainsKey(KeyOf(owner, "GetEnumerator", [])) ? owner.GetInterfaces().FirstOrDefault(static i => i.Name == "IReadOnlyList`1" && i.GenericTypeArguments[0].IsValueType)?.GenericTypeArguments[0] : null;

    /// <summary>Whether a class is a dictionary by texts of which FerroUI has the function that gives its keys.</summary>
    private bool IsKeyed(Type owner) => IsOwned(owner) && owner.GetInterfaces().Any(static i => i.Name == "IDictionary`2" && i.GenericTypeArguments[0].FullName == "System.String")
        && model.Members.GetValueOrDefault(FormOf(owner).Type!.Path)?.Exists(i => i.Name == "keys" && IsOwn(i)) == true;

    /// <summary>What such a dictionary answers by its keys and the value of each.</summary>
    public string? Keyed(Type owner, MethodInfo asked)
    {
        if (!IsKeyed(owner)) return null;
        const string Pairs = "global::System.Linq.Enumerable.Select(ReadKeys(), key => global::System.Collections.Generic.KeyValuePair.Create(key, this[key]))";
        var ps = asked.GetParameters();
        var one = ps.Length > 0 ? Escape(ps[0].Name!) : "";
        var holds = ps is [{ ParameterType.Name: "KeyValuePair`2" }] ? $"TryGetValue({one}.Key, out var known) && ReferenceEquals(known, {one}.Value)" : null;
        return asked.Name switch
        {
            "get_Item" => $"=> TryGetValue(FerroBound.NotNull({one}), out var known) ? known : throw new global::System.Collections.Generic.KeyNotFoundException($\"The given key '{{{one}}}' was not present in the dictionary.\");",
            "get_Keys" => "=> ReadKeys();",
            "get_Values" => "=> global::System.Array.ConvertAll(ReadKeys(), key => this[key]);",
            "get_IsReadOnly" => "=> false;",
            "GetEnumerator" => $"=> {Pairs}.GetEnumerator();",
            "CopyTo" => $"=> global::System.Linq.Enumerable.ToArray({Pairs}).CopyTo({one}, {Escape(ps[1].Name!)});",
            "Add" when holds != null => $"=> Add({one}.Key, {one}.Value);",
            "Contains" when holds != null => $"=> {holds};",
            "Remove" when holds != null => $"=> {holds} && Remove({one}.Key);",
            _ => null,
        };
    }

    /// <summary>What a list of known objects writes into an array: all that its enumerator gives, which it asks once.</summary>
    private string? Copied(Type owner, MethodInfo m)
        => m.Name == "CopyTo" && IsKnown(owner) && m.GetParameters() is [{ ParameterType: { IsArray: true } into, Name: { } array }, { ParameterType.FullName: "System.Int32", Name: { } at }]
            && Bind(owner, ["get_enumerator"], false, [], into, []) is { } body && body.LastIndexOf("return ", StringComparison.Ordinal) is > 0 and var last
                ? $"{body[..last]}{body[(last + "return ".Length)..^"; }".Length]}.CopyTo({Escape(array)}, {Escape(at)}); }}" : null;

    /// <summary>What compares the values of an owned type.</summary>
    private string? OwnedComparison(Type owner, MethodInfo m)
    {
        var ps = m.GetParameters();
        var type = FormOf(owner).Type!;
        // A small struct is compared where it lies.
        if (!IsOwned(owner))
        {
            if (m.Name == "Equals" && ps is [{ } same] && same.ParameterType == owner && HasOwnEquality(owner))
                return Bind(owner, ["value_equals"], false, [("other", owner, false)], m.ReturnType, [])?.Replace("other", Escape(same.Name!), StringComparison.Ordinal) is { } body
                    ? owner.IsValueType ? body : $"{{ if ({Escape(same.Name!)} is null) return false;{body[1..]}" : null;
            if (m.Name == "GetHashCode" && ps.Length == 0 && HasOwnEquality(owner) && Bind(owner, ["value_hash"], false, [], m.ReturnType, []) is { } number) return number;
            if (m.Name is not ("op_Equality" or "op_Inequality")) return null;
        }
        AbiItem? Find(string name) => model.Members.GetValueOrDefault(type.Path)?.FirstOrDefault(i => i.Name == name && i.Function != null);
        if (m.Name is "op_Equality" or "op_Inequality")
            return $"=> {(m.Name == "op_Inequality" ? "!" : "")}{(owner.IsValueType ? $"{Escape(ps[0].Name!)}.Equals({Escape(ps[1].Name!)})" : $"object.Equals({Escape(ps[0].Name!)}, {Escape(ps[1].Name!)})")};";
        if (m.Name == "Equals" && ps is [{ } one])
        {
            bool any = one.ParameterType.FullName == "System.Object";
            if (any && HasTypedEquals(owner)) return $"=> {Escape(one.Name!)} is {format(owner)} other && Equals(other);";
            if (!any && one.ParameterType != owner || Find("value_equals") is not { } equals) return null;
            Used.Add(equals.Function!);
            var other = any ? "known" : Escape(one.Name!);
            var missing = any ? $"{Escape(one.Name!)} is not {format(owner)} known" : owner.IsValueType ? null : $"{other} is null";
            return $"{{ {(missing == null ? "" : $"if ({missing}) return false; ")}if (ReferenceEquals(_ferro, {other}._ferro)) return true; byte same; FerroAbi.Check(FerroAbi.{equals.Function}(FerroHandle, {other}.FerroHandle, &same)); global::System.GC.KeepAlive(_ferro); global::System.GC.KeepAlive({other}._ferro); return same != 0; }}";
        }
        if (m.Name != "GetHashCode" || ps.Length > 0) return null;
        if (Find("value_hash") is { } hash)
        {
            Used.Add(hash.Function!);
            return $"{{ int hash; FerroAbi.Check(FerroAbi.{hash.Function}(FerroHandle, &hash)); return hash; }}";
        }
        // The numbers of a value that FerroUI compares but does not count.
        var numbers = owner.GetProperties(BindingFlags.Public | BindingFlags.Instance).Where(p => p.GetIndexParameters().Length == 0 && p.PropertyType.IsValueType && Getter(owner, p) != null).Select(static p => p.Name).Take(8).ToArray();
        return numbers.Length == 0 ? null : $"=> global::System.HashCode.Combine({string.Join(", ", numbers)});";
    }

    /// <summary>The body of a method behind the question whether it has anything to do (<c>needless</c>), which .NET answers by itself.</summary>
    public string Unless(Type owner, MethodInfo m, string body)
        => table.Needless.TryGetValue(KeyOf(owner, m.Name, m.GetParameters()), out var when) ? $"{{ if ({string.Join(" && ", when.Split(' ').Select(static one => Compares().Replace(one, static by => by.Value == "=" ? " == " : $" {by.Value} ")))}) return; {body["{ ".Length..]}" : body;

    [System.Text.RegularExpressions.GeneratedRegex("[<>]?=")]
    private static partial System.Text.RegularExpressions.Regex Compares();

    /// <summary>The members that keep what a getter makes, and the getter over them: what a static property gives, once for each
    /// thread, as each has its own handles, or once for all where it is a constant of FerroUI; and what an object that never changes gives, with its handle.</summary>
    public List<string> KeptMembers(Type owner, PropertyInfo p, ref string read)
    {
        if (p.GetIndexParameters().Length > 0 || read.Length == 0) return [];
        if (!p.GetMethod!.IsStatic && IsDescribed(owner)) return SaidByDescription(owner, p, ref read);
        // What another object has is kept there.
        if (Path().IsMatch(read)) return [];
        if (!p.GetMethod!.IsStatic && read[0] == '{' && IsOwned(owner) && FactsOf(owner).Contains(AbiModel.Snake(p.Name)))
        {
            var fact = FieldName(AbiModel.Snake(p.Name));
            // One that is released has none.
            read = $"{{ if (FerroHandle != 0 && {fact} is {{ }} known) return known; {read[2..]}";
            return [$"internal {format(p.PropertyType)}? {fact};"];
        }
        // A span is over an array.
        var type = ListOf(p.PropertyType) is { IsSpan: true } list ? format(list.Item) + "[]" : format(p.PropertyType);
        if (p.GetMethod!.IsStatic)
        {
            if (p.SetMethod != null) return [];
            if (p.PropertyType.IsValueType)
            {
                if (Asked().Matches(read) is not [{ } asked] || !model.Constants.Contains(asked.Groups[1].Value)) return [];
                List<string> constant = [$"private static readonly {type} s_{AbiModel.Snake(p.Name)} = Read{p.Name}();", $"private static {type} Read{p.Name}() {read}"];
                read = $"=> s_{AbiModel.Snake(p.Name)};";
                return constant;
            }
            if (!IsOwned(p.PropertyType)) return [];
            List<string> members = [$"[global::System.ThreadStatic] private static {type} t_{AbiModel.Snake(p.Name)};", $"private static {type} Make{p.Name}() {read}"];
            read = $"=> t_{AbiModel.Snake(p.Name)} ??= Make{p.Name}();";
            return members;
        }
        // An object that is known and nobody sets stays the same one.
        if (!IsOwned(owner) || !IsImmutable(FormOf(owner).Type!) && !(p.GetSetMethod() == null && IsKnown(owner) && IsKnown(p.PropertyType)) || !IsKept(p.PropertyType)) return [];
        int place = PlaceOf(owner, p);
        if (place < 0) return [];
        var ferro = owner.IsValueType ? "Ferro" : "_ferro";
        List<string> reader = [$"private {type} Read{p.Name}() {read}"];
        read = $"=> {ferro}.Kept({place}) is {type} known ? known : {ferro}.Keep({place}, Read{p.Name}());";
        return reader;
    }

    /// <summary>The functions a body calls.</summary>
    [System.Text.RegularExpressions.GeneratedRegex(@"\bFerroAbi\.(ferro_\w+)\(")]
    private static partial System.Text.RegularExpressions.Regex Asked();

    [System.Text.RegularExpressions.GeneratedRegex(@"^=> \w+(\.\w+)+;$")]
    private static partial System.Text.RegularExpressions.Regex Path();

    /// <summary>Whether a value is an object, which is not made twice.</summary>
    private bool IsKept(Type t) => !t.IsEnum && !t.IsPrimitive && FormOf(t).Form != Form.Value && Nullable(t) == null && t.FullName != "System.TimeSpan";

    /// <summary>An object FerroUI gives: the one of .NET for its handle.</summary>
    private string? Made(Type t, string handle)
    {
        if (_given != null) return $"global::{Profile.Source.Namespace("Media.NativeMedia")}.Taken<{format(t)}>({_given}, {handle})!";
        if (IsKnown(t)) return $"(({format(t)}?)global::{KnownBase(t)}.Of({handle}))!";
        if (table.Made.TryGetValue(t.FullName ?? "", out var made)) return string.Format(System.Globalization.CultureInfo.InvariantCulture, made, handle);
        // An interface FerroUI has the objects of: the class that asks them.
        var by = IsOwned(t) ? format(t) : t.IsInterface && table.Backed.TryGetValue(t.FullName ?? "", out var name) ? $"global::{t.Namespace}.{name}" : null;
        return by == null ? null : $"({handle} == 0 ? default({format(t)}) : new {by}({handle}))";
    }

    /// <summary>An element FerroUI gives back: the object it has, or one of its class.</summary>
    public string Taken(Type of) => IsPeer(of) ? $"({format(of)})global::{Profile.Source.Namespace("Automation.Peers.AutomationPeer")}.Take({{0}})!" : $"FerroObjects.Take<{format(of)}>({{0}})!";

    /// <summary>The body of a member that is one function of FerroUI (<c>fed</c>).</summary>
    public string? Fed(Type owner, MethodInfo m)
    {
        if (!table.Fed.TryGetValue(KeyOf(owner, m.Name, m.GetParameters()), out var text)) return null;
        var (name, use) = (text[..text.IndexOf('|')], text[(text.IndexOf('|') + 1)..]);
        var (form, type) = FormOf(owner);
        var says = m.GetParameters().Select(static p => (Name: Escape(p.Name!), Type: p.ParameterType))
            .Concat(owner.GetFields(BindingFlags.NonPublic | BindingFlags.Instance | BindingFlags.DeclaredOnly).Select(static f => (f.Name, Type: f.FieldType))).ToArray();
        foreach (var item in type is null ? [] : (model.Members.GetValueOrDefault(type.Path) ?? []).Where(i => i.Name == name && i.Receiver == null && i.Function != null))
        {
            var taken = item.Parameters.Select(i => says.SelectMany(static one => one.Type.GetProperties(), static (one, p) => (one, p)).Where(pair => AbiModel.Snake(pair.p.Name) == i.Name)
                .Select(static pair => ($"{pair.one.Name}.{pair.p.Name}", pair.p.PropertyType, false)).FirstOrDefault()).ToArray();
            if (taken.Any(static one => one.PropertyType is null)) continue;
            foreach (var way in new[] { item.ByValue != null ? item with { Function = item.ByValue } : null, item }.OfType<AbiItem>())
            {
                // The answer is of the type one of the values has.
                var answers = model.Functions.TryGetValue(way.Function!, out var declared) ? taken.Select(static one => one.PropertyType).FirstOrDefault(t => FormOf(t).Type?.Struct + "*" == declared[^1].Type) : null;
                if (answers is null || Call(owner, form, type!, way, taken, answers, false, null) is not { } body) continue;
                int at = body.LastIndexOf("return ", StringComparison.Ordinal);
                Used.Add(way.Function!);
                return $"{body[..at]}{string.Format(System.Globalization.CultureInfo.InvariantCulture, use, body[(at + "return ".Length)..^"; }".Length])}; }}";
            }
        }
        throw new InvalidOperationException($"{owner.FullName}.{m.Name} is no function of FerroUI: {Why}");
    }

    // ---- Lists -------------------------------------------------------------------------------------------------------------

    /// <summary>What a list, an array or a span is of.</summary>
    /// <summary>A value of .NET that has no object in FerroUI gets one for the call: made by the call the table has for it, read from its
    /// text, or a collection of the items of a list.</summary>
    private bool Temporary(Writer w, Type t, string e, bool optional)
    {
        var name = w.Name(e);
        string made = $"ulong {name}_made = 0; {(optional && !t.IsValueType ? $"if ({e} is not null) " : "")}";
        string kept = "null";
        if (table.Temporary.TryGetValue(t.FullName ?? "", out var call))
        {
            var parts = call.Split('|');
            // One of the functions of the binding itself has its whole name.
            bool isOwn = parts[0].StartsWith("global::", StringComparison.Ordinal);
            made += (isOwn ? "global::FerroUI.DotNet.Interop.FerroNative.Check(" : "FerroAbi.Check(FerroAbi.") + string.Format(System.Globalization.CultureInfo.InvariantCulture, parts[0], e, $"&{name}_made") + ");";
            if (!isOwn) Used.Add(parts[0][..parts[0].IndexOf('(')]);
            if (parts.Length > 1) kept = string.Format(System.Globalization.CultureInfo.InvariantCulture, parts[1], e);
            foreach (var other in parts.Skip(2)) w.After.Add($"global::System.GC.KeepAlive({string.Format(System.Globalization.CultureInfo.InvariantCulture, other, e)});");
        }
        else if (table.Texts.TryGetValue(t.FullName ?? "", out var text))
        {
            var parts = text.Split('|');
            Used.Add(parts[0]);
            made += $"fixed (byte* {name}_text = FerroBound.Utf8({string.Format(System.Globalization.CultureInfo.InvariantCulture, parts[1], e)}, stackalloc byte[256], out long {name}_length)) FerroAbi.CheckFormat(FerroAbi.{parts[0]}({name}_text, {name}_length, &{name}_made));";
        }
        else if (!IsOwned(t) && FormOf(t) is (Form.Owned, { } collection) && model.Members.GetValueOrDefault(collection.Path)?.FirstOrDefault(static i => i.Name == "from_items" && i.Function != null) is { } from
            && t.GetInterfaces().Select(ListOf).FirstOrDefault(static l => l != null) is { } list && FormOf(list.Item).Form == Form.Element)
        {
            Used.Add(from.Function!);
            w.Before.Add($"var {name}_items = FerroBound.Items<{format(list.Item)}>({e}{(optional ? " ?? []" : "")}).ToArray(); var {name}_handles = global::System.Array.ConvertAll({name}_items, static item => item.FerroHandle);");
            made += $"fixed (ulong* {name}_first = {name}_handles) FerroAbi.Check(FerroAbi.{from.Function}({name}_first, {name}_handles.Length, &{name}_made));";
            kept = name + "_items";
        }
        else return false;
        w.Before.Add($"{made} using var {name} = new FerroBound.Temporary({name}_made, {kept});");
        w.Arguments.Add(name + ".Handle");
        return true;
    }

    /// <summary>Reads the measures of an object into the field that has them.</summary>
    public string Measure(Type owner, string measures)
    {
        var item = model.Members[FormOf(owner).Type!.Path].First(static i => i.Name == "measures");
        Used.Add(item.Function!);
        return $"{{ fixed ({measures}* measures = &_measures) FerroAbi.Check(FerroAbi.{item.Function}(FerroHandle, measures)); global::System.GC.KeepAlive(_ferro); _isMeasured = true; }}";
    }

    private static (Type Item, bool IsSpan)? ListOf(Type t)
    {
        if (t.IsArray) return (t.GetElementType()!, true);
        if (!t.IsConstructedGenericType) return null;
        return t.GetGenericTypeDefinition().FullName switch
        {
            "System.ReadOnlySpan`1" or "System.Span`1" or "System.ReadOnlyMemory`1" => (t.GenericTypeArguments[0], true),
            "System.Collections.Generic.IReadOnlyList`1" or "System.Collections.Generic.IEnumerable`1" or "System.Collections.Generic.IList`1" or "System.Collections.Generic.IReadOnlyCollection`1"
                or "System.Collections.Generic.List`1" or "System.Collections.Generic.List`1+Enumerator" or "System.Collections.Generic.IEnumerator`1" or "System.Collections.Immutable.ImmutableArray`1"
                or "System.Collections.Generic.IAsyncEnumerable`1" => (t.GenericTypeArguments[0], false),
            _ => null,
        };
    }

    /// <summary>The type of C# that lies in memory as an item of a C array does.</summary>
    private string? SameLayout(Type item, string c)
    {
        if (Numbers.TryGetValue(item.FullName ?? "", out var number) && number.C == c) return number.Cs;
        if (item.FullName == "System.Char" && c == "uint16_t") return "char";
        return FormOf(item) is (Form.Value, { } type) && type.Struct == c && HasLayout(item) ? format(item) : null;
    }

    private bool IsList(AbiParameter p, Queue<AbiParameter> c) => p.Type.EndsWith('*') && c.Count > 0 && c.Peek().Name.StartsWith(p.Name + "_count", StringComparison.Ordinal);

    /// <summary>Passes a list as the address of its first item and their number; nothing is copied where the items lie in a row.</summary>
    private bool InList(Writer w, AbiParameter p, Queue<AbiParameter> c, Type t, string e)
    {
        // What is read to its end first, as a stream.
        if (table.Handles.TryGetValue(t.FullName ?? "", out var read)) (e, t) = (string.Format(System.Globalization.CultureInfo.InvariantCulture, read, e), typeof(byte[]));
        // Bytes that have a name are those of a file.
        else if (t.FullName == "System.String" && p.Type == "const uint8_t*") (e, t) = ($"global::System.IO.File.ReadAllBytes({e})", typeof(byte[]));
        if (ListOf(t) is not { } list) return Fail($"list from {t.Name}");
        c.Dequeue();
        if (!p.Type.StartsWith("const ", StringComparison.Ordinal) && t.Name != "Span`1") return Fail($"a list to write from {t.Name}");
        var name = w.Name(e);
        var bare = p.Type[(p.Type.StartsWith("const ", StringComparison.Ordinal) ? "const ".Length : 0)..^1];
        if (SameLayout(list.Item, bare) is { } same)
        {
            w.Before.Add($"global::System.{(t.Name == "Span`1" ? "Span" : "ReadOnlySpan")}<{same}> {name} = {(t.Name == "ReadOnlyMemory`1" ? e + ".Span" : list.IsSpan ? e : $"FerroBound.Items({e})")};");
            w.Fixed.Add($"fixed ({same}* {name}_first = {name})");
            w.Arguments.Add(same == "char" ? $"(ushort*){name}_first" : $"{name}_first"); w.Arguments.Add($"{name}.Length");
            return true;
        }
        if (FormOf(list.Item) is (Form.Inline, { } inline) && inline.Struct == bare && HasLayout(list.Item))
        {
            w.Before.Add($"var {name} = global::System.Array.ConvertAll(FerroBound.Items({e}).ToArray(), static item => item._held);");
            w.Fixed.Add($"fixed ({LayoutOf(list.Item)}* {name}_first = {name})");
            w.Arguments.Add($"{name}_first"); w.Arguments.Add($"{name}.Length");
            return true;
        }
        bool isWritten = t.Name == "Span`1" && !p.Type.StartsWith("const ", StringComparison.Ordinal), areElements = FormOf(list.Item).Form == Form.Element;
        if (bare != "FerroHandle" || !IsOwned(list.Item) && !areElements || list.IsSpan && !t.IsArray && !isWritten) return Fail($"list of {list.Item.Name}");
        if (areElements) w.Before.Add("global::FerroUI.DotNet.Interop.FerroChanges.TakeIfPending();");
        // The items stay alive until FerroUI has read their handles.
        w.Before.Add($"var {name}_items = {(isWritten ? e : $"FerroBound.Items({e})")}.ToArray(); var {name} = global::System.Array.ConvertAll({name}_items, static item => item.FerroHandle);");
        w.After.Insert(0, $"global::System.GC.KeepAlive({name}_items);");
        // FerroUI put the handles in another order: the items follow.
        if (isWritten) w.After.Add($"for (int __at = 0; __at < {name}.Length; __at++) {{ ulong __handle = {name}[__at]; {e}[__at] = global::System.Array.Find({name}_items, item => item.FerroHandle == __handle)!; }}");
        w.Fixed.Add($"fixed (ulong* {name}_first = {name})");
        w.Arguments.Add($"{name}_first"); w.Arguments.Add($"{name}.Length");
        return true;
    }

    /// <summary>Takes a list FerroUI writes into the room of the caller.</summary>
    private string? OutList(Writer w, AbiParameter p, Queue<AbiParameter> c, Type t)
    {
        var bare = p.Type[..^1];
        if (bare == "int32_t" && !w.Text && ListOf(t) is null && OfMembers(t) is { } members)
        {
            c.Dequeue(); c.Dequeue();
            w.Text = true;
            w.Before.Add("int* __room = stackalloc int[16]; var __text = new FerroBound.List<int>(__room, 16);");
            w.Arguments.Add("__text.Room"); w.Arguments.Add("__text.Size"); w.Arguments.Add("__text.Count");
            return $"new {format(t)}(__text.Take(static number => {members.Made.Replace("= member", $"= ({format(members.Members)})number", StringComparison.Ordinal)}))";
        }
        if (ListOf(t) is not { } list || w.Text) return No($"{t.Name} from a list");
        c.Dequeue(); c.Dequeue();
        var same = SameLayout(list.Item, bare);
        // A class that has nothing but the struct of C is made of each.
        bool isHeld = same == null && FormOf(list.Item) is (Form.Inline, { } inline) && inline.Struct == bare && HasLayout(list.Item);
        if (isHeld) same = LayoutOf(list.Item);
        // The members of an enumeration have the numbers of .NET in an own function.
        bool isNumbered = w.IsOwn && bare == "int32_t" && list.Item.IsEnum && list.Item.GetEnumUnderlyingType().FullName == "System.Int32";
        if (isNumbered) same = format(list.Item);
        var made = same != null || bare != "FerroHandle" ? null : FormOf(list.Item).Form == Form.Element ? string.Format(System.Globalization.CultureInfo.InvariantCulture, Taken(list.Item), "handle") : Made(list.Item, "handle");
        if (same == null && made == null) return No($"list of {list.Item.Name}");
        var of = same ?? "ulong";
        w.Text = true;
        w.Before.Add($"{of}* __room = stackalloc {of}[16]; var __text = new FerroBound.List<{of}>(__room, 16);");
        w.Arguments.Add(same == "char" ? "(ushort*)__text.Room" : isNumbered ? "(int*)__text.Room" : "__text.Room"); w.Arguments.Add("__text.Size"); w.Arguments.Add("__text.Count");
        var array = isHeld ? $"__text.Take(static held => new {format(list.Item)}(held))" : same != null ? "__text.Take()" : $"__text.Take({(made!.Contains(", _", StringComparison.Ordinal) ? "" : "static ")}handle => {made})";
        return t.IsConstructedGenericType && t.GetGenericTypeDefinition().FullName switch
        {
            "System.Collections.Immutable.ImmutableArray`1" => $"global::System.Runtime.InteropServices.ImmutableCollectionsMarshal.AsImmutableArray({array})",
            "System.Collections.Generic.List`1" => $"new({array})",
            "System.Collections.Generic.List`1+Enumerator" => $"new global::System.Collections.Generic.List<{format(list.Item)}>({array}).GetEnumerator()",
            "System.Collections.Generic.IAsyncEnumerable`1" => $"global::System.Linq.AsyncEnumerable.ToAsyncEnumerable({array})",
            "System.Collections.Generic.IEnumerator`1" => $"((global::System.Collections.Generic.IEnumerable<{format(list.Item)}>){array}).GetEnumerator()",
            _ => null,
        } is { } other ? other : array;
    }
}
