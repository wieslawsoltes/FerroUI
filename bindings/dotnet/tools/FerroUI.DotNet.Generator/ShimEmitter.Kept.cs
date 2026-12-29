using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Reflection;
using System.Text;

namespace FerroUI.DotNet.Generator;

/// <summary>Classes that keep values in .NET: what each property takes, the immutable form of a value, what two are compared by, and the classes that pass
/// their members on to an object they keep.</summary>
internal sealed partial class ShimEmitter
{
    private const string NotNull = "global::FerroUI.DotNet.Interop.FerroBound.NotNull";

    /// <summary>The body of a method that is a function of what the object has.</summary>
    private string? Kept(Type owner, MethodInfo m) => Forwarded(owner, m) ?? Binder?.Held(owner, m) ?? Immutable(owner, m) ?? Effect(owner, m) ?? Affecting(owner, m) ?? Merged(owner, m) ?? InOrder(owner, m) ?? InFile(owner, m) ?? Shown(owner, m);

    // ---- An object that is kept ------------------------------------------------------------------------------------------------

    private Type? KeptBy(Type owner) => _table.Keeps.TryGetValue(owner.FullName ?? "", out var name) ? owner.Assembly.GetType(name, throwOnError: true) : null;

    /// <summary>The fields of a class that passes its members on.</summary>
    private void EmitKept(StringBuilder sb, Type t, string indent)
    {
        if (KeptBy(t) is not { } kept) return;
        sb.AppendLine($"{indent}private {FormatType(kept)} {AbiBinder.Kept}{(kept.GetConstructor([]) != null ? " = new()" : "")};");
        if (kept.IsAssignableFrom(t)) sb.AppendLine($"{indent}private {FormatType(LastPoint(kept.GetMethods())!.ParameterType)} {AbiBinder.LastPoint};");
    }

    private static ParameterInfo? LastPoint(params MethodInfo[] methods) => methods.SelectMany(static m => m.GetParameters()).LastOrDefault(static p => p.ParameterType.FullName == ProjectionProfile.Current.Source.Namespace("Point"));

    /// <summary>A member of the object a class keeps, under the same name. A class that is such an object itself knows the last point it passed on.</summary>
    private string? Forwarded(Type owner, MethodInfo m)
    {
        if (KeptBy(owner) is not { } kept) return null;
        var ps = m.GetParameters();
        if (m.Name == "Dispose" && ps is [{ ParameterType.FullName: "System.Boolean" }]) return $"{{ if ({Esc(ps[0].Name!)}) {AbiBinder.Kept} = null; }}";
        if (!kept.GetInterfaces().Prepend(kept).SelectMany(static t => t.GetMethods()).Any(own => own.Name == m.Name && own.GetParameters().Select(p => FormatType(p.ParameterType)).SequenceEqual(ps.Select(p => FormatType(p.ParameterType))))) return null;
        var call = $"{AbiBinder.Kept}.{Esc(m.Name)}({string.Join(", ", ps.Select(static p => Esc(p.Name!)))});";
        return kept.IsAssignableFrom(owner) && LastPoint(m) is { } point ? $"{{ {call} {AbiBinder.LastPoint} = {(ps.Contains(point) ? Esc(point.Name!) : "default")}; }}" : "=> " + call;
    }

    /// <summary>The property a class has in place of one with an old name, as the message of the attribute for that says.</summary>
    private static string? NowNamed(Type owner, PropertyInfo p)
        => SafeCustomAttributes(p).FirstOrDefault(static a => a.AttributeType.FullName == "System.ObsoleteAttribute")?.ConstructorArguments is [{ Value: string text }, ..]
            && text.Split(' ') is ["Use", var name, "instead."] && owner.GetProperty(name)?.PropertyType == p.PropertyType ? Esc(name) : null;

    /// <summary>What an interface asks for that a class of these packages leaves to the runtime, as a transition between pages: a call with the object
    /// and the parameters by their names.</summary>
    private string? Served(Type owner, MethodInfo m)
        => m.IsStatic ? null : owner.GetInterfaces().Where(i => _table.Served.ContainsKey(i.FullName ?? "") && i.GetMethods().Any(own => own.Name == m.Name)).Select(i =>
            $"=> {_table.Served[i.FullName!]}.{Esc(m.Name)}(this, {string.Join(", ", m.GetParameters().Select(static p => $"{Esc(p.Name!)}: {Esc(p.Name!)}"))});").FirstOrDefault();

    // ---- Members that are the same for all types that have them -------------------------------------------------------------------

    /// <summary>The declaration of the properties whose change makes something of an object invalid, by the method for that: <c>AffectsMeasure</c> calls
    /// <c>InvalidateMeasure</c>, and what has no such method tells who draws it. The geometry of an element has its size and not its place.</summary>
    private string? Affecting(Type owner, MethodInfo m)
    {
        if (!m.IsStatic || !m.Name.StartsWith("Affects", StringComparison.Ordinal) || m.GetParameters() is not [{ ParameterType.IsArray: true } properties]) return null;
        bool Has(string name) => owner.GetMethods(BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance).Any(o => o.Name == name);
        var what = m.Name["Affects".Length..];
        // One written by hand gets the change.
        var does = _kernel.ExplicitMembers.Contains($"{GetTypeKey(owner)}::M:Invalidate{what}`0({_profile.Source.TypePrefix}PropertyChangedEventArgs)") ? $"Invalidate{what}(e)" : Has("Invalidate" + what) ? $"Invalidate{what}()" : Has("RaiseInvalidated") ? "RaiseInvalidated(global::System.EventArgs.Empty)" : null;
        var known = $"e.Sender is {(m.IsGenericMethodDefinition ? m.GetGenericArguments()[0].Name : FormatType(owner))} known";
        if (what == "Geometry" && owner.GetField("BoundsProperty", BindingFlags.Public | BindingFlags.Static | BindingFlags.FlattenHierarchy) != null)
            known += $" && !(e.Property == BoundsProperty && ((global::{_profile.Source.Namespace("Rect")})e.OldValue!).Size == ((global::{_profile.Source.Namespace("Rect")})e.NewValue!).Size)";
        return does == null ? null : $"{{ var observer = new global::{_profile.Source.Namespace("Reactive.AnonymousObserver")}<global::{_profile.Source.Namespace($"{_profile.Source.TypePrefix}PropertyChangedEventArgs")}>(static e => {{ if ({known}) known.{does}; }}); foreach (var property in {Esc(properties.Name!)}) property.Changed.Subscribe(observer); }}";
    }

    /// <summary>Settings over others: what one does not say is as in the other.</summary>
    private string? Merged(Type owner, MethodInfo m)
    {
        if (m.IsStatic || m.Name != "MergeWith" || !owner.IsValueType || m.ReturnType != owner || m.GetParameters() is not [var under] || under.ParameterType != owner || IsBound(owner)) return null;
        var values = owner.GetProperties(BindingFlags.Public | BindingFlags.Instance).Where(p => p.GetSetMethod() != null).Select(p =>
            p.PropertyType.IsEnum && p.PropertyType.GetField("Unspecified") != null ? $"{Esc(p.Name)} = {Esc(p.Name)} == {FormatType(p.PropertyType)}.Unspecified ? {Esc(under.Name!)}.{Esc(p.Name)} : {Esc(p.Name)}"
            : p.PropertyType.IsGenericType ? $"{Esc(p.Name)} = {Esc(p.Name)} ?? {Esc(under.Name!)}.{Esc(p.Name)}" : null).ToArray();
        return values.Contains(null) ? null : $"=> new() {{ {string.Join(", ", values)} }};";
    }

    /// <summary>The order of keys: by their values, one after the other. Another object has none.</summary>
    private string? InOrder(Type owner, MethodInfo m)
    {
        if (m.IsStatic || m.Name != "CompareTo" || !IsRecord(owner) || m.GetParameters() is not [var one] || ComparedBy(owner) is not { Count: > 1 } values) return null;
        var other = Esc(one.Name!);
        string Of(string of) => string.Join(", ", values.Select(p => (p.PropertyType.IsEnum ? "(int)" : "") + of + Esc(p.Name)));
        return one.ParameterType == owner ? $"=> ({Of("")}).CompareTo(({Of(other + ".")}));"
            : $"=> {other} is null ? 1 : {other} is {FormatType(owner)} known ? CompareTo(known) : throw new global::System.ArgumentException(\"Object must be of type {owner.Name}.\", nameof({other}));";
    }

    /// <summary>What writes to a stream, for the name of a file.</summary>
    private string? InFile(Type owner, MethodInfo m)
        => !m.IsStatic && m.GetParameters() is [{ Name: "fileName", ParameterType.FullName: "System.String" } file, .. var rest] && !(Binder!.FormOf(owner).Form != Form.None && Binder.Method(owner, m) != null)
           && owner.GetMethods().Any(o => o.Name == m.Name && o.GetParameters() is [{ ParameterType.FullName: "System.IO.Stream" }, .. var same] && same.Select(static p => p.ParameterType).SequenceEqual(rest.Select(static p => p.ParameterType)))
            ? $"{{ using var stream = global::System.IO.File.Create({Esc(file.Name!)}); {m.Name}({string.Join(", ", rest.Select(static p => Esc(p.Name!)).Prepend("stream"))}); }}" : null;

    /// <summary>A picture FerroUI has draws itself: the context gets it with both rectangles. One that was disposed draws nothing.</summary>
    private string? Shown(Type owner, MethodInfo m)
        => m.Name == "Draw" && m.GetParameters() is [var context, var from, var to] && context.ParameterType.FullName == _profile.Source.Namespace("Media.DrawingContext") && from.ParameterType.FullName == _profile.Source.Namespace("Rect") && to.ParameterType.FullName == _profile.Source.Namespace("Rect") && owner.GetInterfaces().Any(i => i.FullName == _profile.Source.Namespace("Media.IImage"))
            && !owner.IsAbstract && !owner.IsInterface ? $"{{ if ({Media}.HandleOf(this) != 0) {Esc(context.Name!)}.DrawImage(this, {Esc(from.Name!)}, {Esc(to.Name!)}); }}" : null;

    // ---- Properties ------------------------------------------------------------------------------------------------------------

    /// <summary>The accessors of a property that is more than its value, with the field before them where it has one.</summary>
    private (string Field, string Accessors)? KeptProperty(Type owner, PropertyInfo p, string initial)
    {
        // An awaiter is asked once and always goes on later.
        if (p.Name == "IsCompleted" && IsAwaited(owner)) return ("", "=> false;");
        if (KeptBy(owner) is { } kept && kept.GetProperties().Where(o => o.PropertyType == p.PropertyType && o.Name.EndsWith(p.Name, StringComparison.Ordinal)).ToArray() is [var passed])
            return ("", $"{{ get => {AbiBinder.Kept}.{Esc(passed.Name)}; {(p.GetSetMethod() == null ? "" : $"set => {AbiBinder.Kept}.{Esc(passed.Name)} = value; ")}}}");
        // One of several properties: the others can not be set then.
        if (_table.Either.TryGetValue(owner.FullName ?? "", out var either) && either.Split(' ') is var names && Array.IndexOf(names, p.Name) is >= 0 and var at)
            return (at == 0 ? "internal int _chosen;" : "", $"{{ get; set {{ if (_chosen is not (0 or {at + 1})) throw new global::System.InvalidOperationException(\"You can only set either {string.Join(" or ", names)}.\"); _chosen = {at + 1}; field = value; }} }}{initial}");
        string sets = p.GetSetMethod() is { } setter && IsInitOnlySetter(setter) ? "init" : "set";
        if (InRange(owner, p, "value") is { } value && p.GetSetMethod() != null)
            return ($"private {FormatType(p.PropertyType)} {FieldOf(p)}{(initial.Length > 0 ? initial : ";")}", $"{{ get => {FieldOf(p)}; {sets} => {FieldOf(p)} = {value}; }}");
        if (_table.Unset.TryGetValue($"{owner.FullName}.{p.Name}", out var otherwise))
            return ("", $"{{ get => {(p.PropertyType.IsValueType ? "field != default ? field :" : "field ??")} {otherwise}; {(p.GetSetMethod() == null ? "" : sets + "; ")}}}");
        if (p.GetGetMethod() is not { } getter || p.GetSetMethod() != null) return null;
        if (getter.IsStatic && owner.GetField($"<{p.Name}>k__BackingField", BindingFlags.NonPublic | BindingFlags.Static) != null)
        {
            // The value that stands for the default of what it is made of. That is one for each thread.
            if (p.PropertyType == owner && p.Name == "Default" && owner.GetConstructors().Select(static c => c.GetParameters()).FirstOrDefault(static ps => ps.Length > 0 && ps.Skip(1).All(static other => other.IsOptional) && DefaultOf(ps[0].ParameterType) != null) is [var first, ..])
                return ("", $"{{ get => new({FormatType(first.ParameterType)}.Default); }}");
            if (AbiBinder.IsStatic(owner) && Binder?.OfMembers(p.PropertyType) is { } made && made.Members.GetField(p.Name) != null)
                return ("", $"{{ get; }} = new([{made.Made.Replace("= member", $"= {FormatType(made.Members)}.{Esc(p.Name)}", StringComparison.Ordinal)}]);");
        }
        if (owner.IsValueType && !IsPlain(owner, p) && IsCarried(owner, p) && p.PropertyType.IsGenericType && p.PropertyType.GetGenericTypeDefinition().FullName == "System.Collections.Generic.IReadOnlyDictionary`2")
            return ("", $"{{ get => field ?? global::System.Collections.ObjectModel.ReadOnlyDictionary<{string.Join(", ", p.PropertyType.GetGenericArguments().Select(FormatType))}>.Empty; }}");
        return null;
    }

    private static string FieldOf(PropertyInfo p) => $"_{char.ToLowerInvariant(p.Name[0])}{p.Name[1..]}";

    private static PropertyInfo? DefaultOf(Type t) => t.GetProperty("Default", BindingFlags.Public | BindingFlags.Static) is { } own && own.PropertyType == t ? own : null;

    /// <summary>A number as a property takes it: another one is refused, or the nearest is taken (<c>ranges</c>).</summary>
    private string? InRange(Type owner, PropertyInfo p, string value)
    {
        if (!_table.Ranges.TryGetValue($"{owner.FullName}.{p.Name}", out var range)) return null;
        var parts = range.Split('|');
        // The value says itself whether it is one.
        if (parts[0] is "when" or "apart")
        {
            // A condition, or flags of which a value has one of each two.
            var holds = parts[0] == "when" ? string.Format(System.Globalization.CultureInfo.InvariantCulture, parts[1], value)
                : string.Join(" && ", parts[1].Split(',').Select(two => string.Join(" | ", two.Split(' ').Select(flag => $"{FormatType(p.PropertyType)}.{flag}"))).Select(both => $"({value} & ({both})) != ({both})"));
            return $"{holds} ? {value} : throw new global::System.{(p.GetSetMethod() is { } refuses ? _plain.Exception(refuses) : null) ?? "ArgumentException"}(\"{parts[2]}\")";
        }
        if (parts[0] == "valid") return $"{value}?.IsValid() != false ? {value} : throw new global::System.ArgumentException(\"{parts[2]}\")";
        string number = p.PropertyType.IsEnum ? $"(int){value}" : value, least = parts[0], most = parts[1];
        if (parts.Length < 3) return $"global::System.Math.Clamp({number}, {least}, {most})";
        var said = string.Join(" && ", new[] { least.Length > 0 ? $"{number} >= {least}" : "", most.Length > 0 ? $"{number} <= {most}" : "" }.Where(static s => s.Length > 0));
        if (p.PropertyType.Name == "Nullable`1") said = $"{value} is null || {said}";
        bool isOfRange = p.GetSetMethod() is { } set && _plain.Exception(set) == "ArgumentOutOfRangeException";
        return $"{said} ? {value} : throw new global::System.{(isOfRange ? $"ArgumentOutOfRangeException(\"value\", {value}, " : "ArgumentException(")}\"{parts[2]}\")";
    }

    // ---- Constructors ----------------------------------------------------------------------------------------------------------

    /// <summary>The object a constructor is given to pass its members on to.</summary>
    private string? KeptConstructor(Type owner, ConstructorInfo c)
        => KeptBy(owner) is { } kept && c.GetParameters().FirstOrDefault(p => kept.IsAssignableFrom(p.ParameterType)) is { } given ? $"{{ {AbiBinder.Kept} = {NotNull}({Esc(given.Name!)}); }}" : null;

    /// <summary>What a constructor does with the value it has for a property. One that can be set later takes what it is given at first: whether it can have it
    /// is asked when it is used.</summary>
    private string Given(Type owner, PropertyInfo property, string value)
        => property.GetSetMethod() != null && _table.Ranges.ContainsKey($"{owner.FullName}.{property.Name}") ? $" {FieldOf(property)} = {value};"
            : $" {(property.Name == value ? "this." : "")}{Esc(property.Name)} = {InRange(owner, property, value) ?? value};";

    /// <summary>What a constructor does, and the collection of its parts, which is set once: an object FerroUI has comes with one.</summary>
    private string WithParts(Type owner, string body)
    {
        if (FirstParts(owner) is not { Length: > 0 } first) return body;
        int at = body.IndexOf($" this.{Esc(_table.Parts[owner.FullName!])} = ", StringComparison.Ordinal), end = at < 0 ? 0 : body.IndexOf(';', at) + 1;
        return at < 0 ? "{" + first + body[1..] : body[at..end].EndsWith("();", StringComparison.Ordinal) ? "{" + first + body[1..at] + body[end..] : body;
    }

    /// <summary>The properties a constructor sets though no parameter has their name and type.</summary>
    private IEnumerable<(PropertyInfo Property, string Value)> CarriedOtherwise(Type owner, ConstructorInfo c, PropertyInfo[] own, HashSet<string> known)
    {
        var parameters = c.GetParameters();
        bool isDefaulted = owner.IsValueType && DefaultOf(owner) != null;
        PropertyInfo? Named(string name) => own.FirstOrDefault(p => !known.Contains(p.Name) && string.Equals(p.Name, name, StringComparison.OrdinalIgnoreCase));
        foreach (var parameter in parameters.Where(p => !p.ParameterType.IsByRef && !known.Contains(p.Name!)))
        {
            var (type, name) = (parameter.ParameterType, Esc(parameter.Name!));
            // No value is the one the class has that can change.
            if (Named(parameter.Name!) is { } optional && type.IsConstructedGenericType && type.GetGenericTypeDefinition().FullName == "System.Nullable`1" && type.GenericTypeArguments[0] == optional.PropertyType)
                yield return (optional, $"{name} ?? {owner.GetInterfaces().Select(i => _table.Twins.GetValueOrDefault(i.FullName ?? "")).OfType<string>().Select(twin => _facts.Properties.GetValueOrDefault($"{twin}.{optional.Name}Property")?.Default).OfType<string>().FirstOrDefault() ?? $"default({FormatType(optional.PropertyType)})"}");
            // The name of what has one.
            else if (isDefaulted && type.FullName == "System.String" && own.FirstOrDefault(p => string.Equals(p.Name + "Name", parameter.Name, StringComparison.OrdinalIgnoreCase) && DefaultOf(p.PropertyType) != null && p.PropertyType.GetConstructor([type]) != null) is { } made)
                yield return (made, $"string.IsNullOrEmpty({name}) ? {FormatType(made.PropertyType)}.Default : new {FormatType(made.PropertyType)}({name})");
            // A number for each property that begins with its name.
            else if (type.FullName == "System.Double" && own.Where(p => p.Name.StartsWith(parameter.Name!, StringComparison.OrdinalIgnoreCase) && p.PropertyType.GetConstructors().Any(static k => k.GetParameters() is [{ ParameterType.FullName: "System.Double" }, { ParameterType.IsEnum: true }])).ToArray() is { Length: > 0 } relative)
                foreach (var each in relative) yield return (each, $"new({name}, default)");
            else if (own.Where(p => !known.Contains(p.Name) && p.PropertyType == type && p.GetSetMethod() != null && p.Name.EndsWith(parameter.Name!, StringComparison.OrdinalIgnoreCase)).ToArray() is [var ending]) yield return (ending, name);
            // What is left of a type, in a constructor of the packages alone.
            else if (c.IsAssembly && parameters.Count(p => p.ParameterType == type && !known.Contains(p.Name!)) == 1 && own.Where(p => !known.Contains(p.Name) && p.PropertyType == type).ToArray() is [var left]) yield return (left, name);
        }
        // The length of the text a part has.
        if (Named("Length") is { PropertyType.FullName: "System.Int32" } length && parameters.FirstOrDefault(static p => p.ParameterType.Name == "ReadOnlySpan`1") is { } text && Array.TrueForAll(parameters, static p => p.Name != "length"))
            yield return (length, $"{Esc(text.Name!)}.Length");
        // What the parameters that are left make together: one class of the type of a property has a constructor with just those.
        if (parameters.Where(p => !p.ParameterType.IsByRef && !known.Contains(p.Name!)).ToArray() is { Length: > 1 } rest && own.Where(p => !known.Contains(p.Name) && p.PropertyType.IsClass && p.GetSetMethod() is null).ToArray() is [var whole]
            && whole.PropertyType.Assembly.GetExportedTypes().Where(t => !t.IsAbstract && t != owner && whole.PropertyType.IsAssignableFrom(t) && t.GetConstructor([.. rest.Select(static p => p.ParameterType)]) != null).ToArray() is [var one])
            yield return (whole, $"new {FormatType(one)}({string.Join(", ", rest.Select(static p => Esc(p.Name!)))})");
    }

    /// <summary>What a value of a class with a default is without one: no family is the default one, and an empty list of settings is none.</summary>
    private string Defaulted(Type owner, Type type, string value)
        => !owner.IsValueType || DefaultOf(owner) == null || type.IsValueType ? value : DefaultOf(type) != null ? $"{value} ?? {FormatType(type)}.Default"
            : type.GetProperty("IsEmpty")?.PropertyType.FullName == "System.Boolean" ? $"{value} is {{ IsEmpty: true }} ? null : {value}" : value;

    // ---- Immutable forms ---------------------------------------------------------------------------------------------------------

    private static bool IsImmutable(Type t) => StripArity(t.Name) is var name && (name.StartsWith("Immutable", StringComparison.Ordinal) || name.StartsWith("IImmutable", StringComparison.Ordinal));

    /// <summary>The immutable form of a value for a place that takes one, or null where the value has none.</summary>
    private string? Immutably(Type from, string value, string name)
    {
        if (IsImmutable(from)) return null;
        if (from.GetMethod("ToImmutable", []) != null) return $"{value}?.ToImmutable()";
        return from.Assembly.GetExportedTypes().Where(AbiBinder.IsStatic).SelectMany(static t => t.GetMethods()).FirstOrDefault(m => m.Name == "ToImmutable" && m.GetParameters() is [var only] && only.ParameterType == from) is { } extension
            ? $"{value} is {{ }} is{name} ? {FormatType(extension.DeclaringType!)}.ToImmutable(is{name}) : null" : null;
    }

    /// <summary>The constructor of an immutable class over the values of another, with the values.</summary>
    private string? MadeOf(Type made, Type from, string value)
    {
        foreach (var c in made.GetConstructors().OrderByDescending(static c => c.GetParameters().Length))
        {
            var values = c.GetParameters().Select(p => from.GetInterfaces().Prepend(from).SelectMany(static t => t.GetProperties()).FirstOrDefault(o => string.Equals(o.Name, p.Name, StringComparison.OrdinalIgnoreCase)) is not { } own ? null
                : p.ParameterType.IsAssignableFrom(own.PropertyType) ? $"{value}{Esc(own.Name)}" : Immutably(own.PropertyType, value + Esc(own.Name), own.Name)).ToArray();
            if (values.Length > 0 && !values.Contains(null)) return $"new {FormatType(made)}({string.Join(", ", values)})";
        }
        // The only value of the type it takes.
        return made.GetConstructors().Select(static c => c.GetParameters()).FirstOrDefault(static ps => ps.Length == 1) is [var one] && from.GetProperties().Where(p => p.PropertyType == one.ParameterType).ToArray() is [var only]
            ? $"new {FormatType(made)}({value}{Esc(only.Name)})" : null;
    }

    private string? Immutable(Type owner, MethodInfo m)
    {
        if (m.Name != "ToImmutable" || m.IsGenericMethod) return null;
        if (!m.IsStatic)
        {
            if (m.GetParameters().Length > 0 || IsBound(owner) || _plain.Body(m) != null) return null;
            if (ItemOf(m.ReturnType) is { } item && owner.GetInterfaces().FirstOrDefault(static i => i.Name == "IEnumerable`1") is { } list)
                return MadeOf(item, list.GenericTypeArguments[0], "item.") is { } each ? $"=> global::System.Linq.Enumerable.ToArray(global::System.Linq.Enumerable.Select(this, static item => {each}));" : null;
            var made = owner.Assembly.GetType($"{owner.Namespace}.Immutable.Immutable{owner.Name}") ?? owner.Assembly.GetType($"{owner.Namespace}.Immutable{owner.Name}");
            if (made == null) return null;
            return made.GetConstructors().Any(c => c.GetParameters() is [var source] && source.ParameterType.IsAssignableFrom(owner)) ? $"=> new {FormatType(made)}(this);" : MadeOf(made, owner, "") is { } own ? $"=> {own};" : null;
        }
        if (m.GetParameters() is not [var value]) return null;
        var (name, type, to) = (Esc(value.Name!), value.ParameterType, m.ReturnType);
        var arms = new List<string>();
        if (type != to) arms.Add($"null => throw new global::System.ArgumentNullException(nameof({name}))");
        if (to.IsClass && type.IsAssignableFrom(to)) arms.Add($"{FormatType(to)} known => known");
        foreach (var known in owner.Assembly.GetExportedTypes().Where(t => type.IsAssignableFrom(t) && t.IsClass && t.GetMethod("ToImmutable", BindingFlags.Public | BindingFlags.Instance | BindingFlags.DeclaredOnly, []) is { } own && to.IsAssignableFrom(own.ReturnType) && t.BaseType!.GetMethod("ToImmutable", []) == null))
            arms.Add($"{FormatType(known)} known => known.ToImmutable()");
        arms.Add("_ => " + (to.IsClass && arms.Count < 3 && MadeOf(to, type, name + ".") is { } over ? over : $"({FormatType(to)}){name}"));
        return $"=> {name} switch {{ {string.Join(", ", arms)} }};";
    }

    // ---- What a value says and is compared by --------------------------------------------------------------------------------------

    /// <summary>The interface another object has to have to be equal, with its values: the public one with most of them.</summary>
    private Type? LikenessOf(Type owner)
        => owner.GetMethods(BindingFlags.Public | BindingFlags.Instance | BindingFlags.DeclaredOnly).Where(static m => m.Name == "Equals").Select(static m => m.GetParameters()).FirstOrDefault(static ps => ps is [{ ParameterType.IsInterface: true }]) is [var asked]
            ? owner.GetInterfaces().Where(i => i.IsPublic && asked.ParameterType.IsAssignableFrom(i)).MaxBy(static i => i.GetProperties().Length) : null;

    private static bool IsRow(Type t) => t.IsGenericType && t.GetGenericTypeDefinition().FullName == "System.Collections.Generic.IReadOnlyList`1";

    private string? FormatLikeness(Type owner, MethodInfo m)
    {
        if (LikenessOf(owner) is not { } kind) return null;
        var values = kind.GetProperties();
        if (m.Name == "GetHashCode") return $"=> global::System.HashCode.Combine({string.Join(", ", values.Take(8).Select(static p => Esc(p.Name) + (IsRow(p.PropertyType) ? "?.Count" : "")))});";
        if (m.Name != "Equals" || m.GetParameters() is not [var one]) return null;
        var other = Esc(one.Name!);
        if (one.ParameterType.FullName == "System.Object") return $"=> {other} is {FormatType(kind)} known && Equals(known);";
        return $"=> {other} is {FormatType(kind)} known && {string.Join(" && ", values.Select(p => IsRow(p.PropertyType) ? $"global::System.Linq.Enumerable.SequenceEqual({Esc(p.Name)} ?? [], known.{Esc(p.Name)} ?? [])"
            : $"global::System.Collections.Generic.EqualityComparer<{FormatType(p.PropertyType)}>.Default.Equals({Esc(p.Name)}, known.{Esc(p.Name)})"))};";
    }
}
