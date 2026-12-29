using System;
using System.Collections.Generic;
using System.Linq;
using System.Reflection;

namespace FerroUI.DotNet.Generator;

/// <summary>The members of classes that have their values in .NET, as an application can derive from them or use them on any thread, and whose work is a
/// function of FerroUI over these values (<c>native/src/members.rs</c>).</summary>
internal sealed partial class AbiBinder
{
    /// <summary>The object a class passes its members on to (<c>keeps</c>), and the last point it was given.</summary>
    public const string Kept = "_kept", LastPoint = "_at";

    /// <summary>Whether the library of this package has functions for a type, or for a member it overrides: its class is unsafe then.</summary>
    public bool HasOwn(Type owner) => FormOf(owner).Type is { } type && (model.Members.GetValueOrDefault(type.Path) ?? []).Any(IsOwn)
        || owner.GetMethods(BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.DeclaredOnly).Any(m => Overridden(owner, m) != null);

    /// <summary>The function of this library for a member of an element that a class of an application may override and ask its base class for: one the class adds,
    /// or one that overrides that of a class above, whose function it may be.</summary>
    private AbiItem? Overridden(Type owner, MethodInfo m)
    {
        bool isNew = (m.Attributes & MethodAttributes.NewSlot) != 0;
        if (m.IsStatic || m is not { IsVirtual: true, IsAbstract: false } || isNew && m.IsFinal || FormOf(owner).Form != Form.Element) return null;
        for (var above = owner; above != null; above = isNew ? null : above.BaseType)
            if (FormOf(above).Type is { } theirs && (model.Members.GetValueOrDefault(theirs.Path) ?? []).FirstOrDefault(i => IsOwn(i) && i.Receiver != null && i.Name == AbiModel.Snake(m.Name)) is { } found) return found;
        return null;
    }

    /// <summary>A member as a function that takes no object, but what the object has under the names of its properties, and then what the member takes.</summary>
    public string? Held(Type owner, MethodInfo m)
    {
        if (m.IsGenericMethod || FormOf(owner) is not (var form, { } type)) return null;
        var parameters = m.GetParameters().Select(static p => (Name: p.Name!, Type: Passed(p), p.IsOut)).ToArray();
        if (Overridden(owner, m) is { } inherited && (Call(owner, form, type, inherited, parameters, m.ReturnType.FullName == "System.Void" ? null : m.ReturnType, false, null) ?? (parameters.Length == 0 ? Elements(inherited.Function!, m.ReturnType) : null)) is { } answer)
        {
            Used.Add(inherited.Function!);
            // What does something, or says whether it did, may run handlers.
            return m.ReturnType.FullName is "System.Void" or "System.Boolean" ? ElementBinder.Entered(answer) : answer;
        }
        int taken = parameters.Count(static p => !p.IsOut);
        foreach (var item in (model.Members.GetValueOrDefault(type.Path) ?? []).Where(i => IsOwn(i) && i.Receiver == null && i.Name == AbiModel.Snake(m.Name)))
        {
            if (item.Parameters.Length < taken || m.IsStatic && item.Parameters.Length > taken) continue;
            var held = item.Parameters[..^taken].Select(i => HeldBy(owner, i.Name)).ToArray();
            if (held.Any(static h => h.Type == null) || Call(owner, Form.None, type, item, [.. held, .. parameters], m.ReturnType.FullName == "System.Void" ? null : m.ReturnType, false, null) is not { } body) continue;
            Used.Add(item.Function!);
            return Refuses?.Invoke(m) == "ArgumentException" ? body.Replace("CheckFormat(", "CheckArgument(", StringComparison.Ordinal) : body;
        }
        return null;
    }

    /// <summary>A static member as a function that is given more than the member takes: <paramref name="known"/> says what each of its parameters is, by the name.</summary>
    public string? With(Type owner, MethodInfo m, Func<string, (string Value, Type Type)?> known)
    {
        if (FormOf(owner).Type is not { } type) return null;
        foreach (var item in (model.Members.GetValueOrDefault(type.Path) ?? []).Where(i => IsOwn(i) && i.Receiver == null && i.Name == AbiModel.Snake(m.Name)))
        {
            var given = item.Parameters.Select(p => (p.Name, Is: known(p.Name))).ToArray();
            if (given.Any(static one => one.Is == null) || Call(owner, Form.None, type, item, [.. given.Select(static one => ("__" + one.Name, one.Is!.Value.Type, false))], m.ReturnType.FullName == "System.Void" ? null : m.ReturnType, false, null) is not { } body) continue;
            Used.Add(item.Function!);
            // Each is asked for once: a template builds something else each time.
            return $"{{ {string.Concat(given.Select(static one => $"var __{one.Name} = {one.Is!.Value.Value}; "))}{body[2..]}";
        }
        return null;
    }

    /// <summary>A property of a list of .NET that FerroUI tells from what is in it: a function that takes the <c>items</c>.</summary>
    public string? OfItems(Type owner, PropertyInfo p)
    {
        if (p.GetMethod is not { IsStatic: false } || FormOf(owner).Type is not { } type || model.Members.GetValueOrDefault(type.Path)?.FirstOrDefault(i => IsOwn(i) && i.Receiver == null && i.Name == AbiModel.Snake(p.Name) && i.Parameters is [{ Name: "items" }]) is not { } item
            || owner.GetInterfaces().FirstOrDefault(static i => i.Name == "IReadOnlyList`1") is not { } list || Call(owner, Form.None, type, item, [("(this)", list, false)], p.PropertyType, false, null) is not { } body) return null;
        Used.Add(item.Function!);
        return body;
    }

    /// <summary>What a class answers through an interface where that is not its public property: a function named after both.</summary>
    public string? Explicit(Type owner, PropertyInfo asked)
    {
        var (form, type) = FormOf(owner);
        if (asked.Name == "Count" && ItemsOf(owner) != null && owner.GetProperty("Length") != null) return "=> Length;";
        if (type == null || form != Form.Element || model.Members.GetValueOrDefault(type.Path)?.FirstOrDefault(i => IsOwn(i) && i.Name == $"{AbiModel.Snake(asked.DeclaringType!.Name)}_{AbiModel.Snake(asked.Name)}") is not { } item
            || Call(owner, form, type, item, [], asked.PropertyType, false, null) is not { } body) return null;
        Used.Add(item.Function!);
        return body;
    }

    /// <summary>A method of an interface an element or an owner answers with a function named after both: of its class, or of one it derives from.</summary>
    public string? Explicit(Type owner, MethodInfo asked)
    {
        var name = $"{AbiModel.Snake(asked.DeclaringType!.Name)}_{AbiModel.Snake(asked.Name)}";
        for (var above = owner; above != null; above = above.BaseType)
        {
            if (FormOf(above) is not (var form, { } type) || form != Form.Element && !IsOwned(above)) return null;
            if (model.Members.GetValueOrDefault(type.Path)?.FirstOrDefault(i => IsOwn(i) && i.Name == name) is not { } item) continue;
            if (Call(owner, form, type, item, [.. asked.GetParameters().Select(static p => (p.Name!, Passed(p), p.IsOut))], asked.ReturnType.FullName == "System.Void" ? null : asked.ReturnType, false, null) is not { } body) return null;
            Used.Add(item.Function!);
            return body;
        }
        return null;
    }

    /// <summary>The functions of the interface that asks for a member an element answers through the interface only (<c>viewed</c>), and of those it extends:
    /// they take the element, as its class gives them its view of it (<c>native/src/managed_views.rs</c>).</summary>
    private IEnumerable<(AbiType Type, AbiItem Item)> Viewed(Type owner, Type asked, string[] names)
        => table.Viewed.GetValueOrDefault(owner.FullName ?? "")?.Split('|').Contains(asked.Name) != true ? []
            : from type in asked.GetInterfaces().Prepend(asked).Select(one => FormOf(one).Type).OfType<AbiType>()
              from item in model.Members.GetValueOrDefault(type.Path) ?? []
              where item is { Function: not null, Receiver: not null } && names.Contains(item.Name)
              from way in new[] { item.ByValue != null ? item with { Function = item.ByValue } : null, item }.OfType<AbiItem>()
              select (type, way);

    /// <summary>The getter or the setter of a property, or a method, of an interface an element answers through that interface only.</summary>
    public string? Viewed(Type owner, MethodInfo asked)
    {
        var name = AbiModel.Snake(asked.IsSpecialName ? asked.Name[4..] : asked.Name);
        bool isSet = asked.IsSpecialName && asked.Name.StartsWith("set_", StringComparison.Ordinal);
        // An event without arguments of its own is raised without them.
        var parameters = asked.GetParameters().Where(static p => p.ParameterType.FullName != "System.EventArgs").Select(p => (p.Name!, Type: Passed(p), p.IsOut)).ToArray();
        // FerroUI has the elements of a logical tree, and no other object is in one: it has no place there.
        string? place = null;
        for (int i = 0; i < parameters.Length; i++)
            if (parameters[i].Type.FullName == Profile.Source.Namespace("LogicalTree.ILogical") && Styled(owner) is { } styled && asked.ReturnType.FullName == "System.Int32")
            {
                place = $"if ({Escape(parameters[i].Item1)} is not {format(styled)} __{parameters[i].Item1}) return -1;";
                parameters[i] = ("__" + parameters[i].Item1, styled, false);
            }
        string[] names = isSet ? ["set_" + name] : asked.IsSpecialName ? [name, "is_" + name] : [name];
        foreach (var (type, item) in Viewed(owner, asked.DeclaringType!, names))
        {
            if (Call(owner, Form.Element, type, item, parameters, asked.ReturnType.FullName == "System.Void" ? null : asked.ReturnType, false, null) is not { } body) continue;
            Used.Add(item.Function!);
            // What does something may run handlers.
            body = isSet || asked.ReturnType.FullName == "System.Void" ? ElementBinder.Entered(body) : body;
            return place == null ? body : $"{{ {place}{body[1..]}";
        }
        return null;
    }

    /// <summary>The function that subscribes to an event without arguments an element has through an interface only.</summary>
    public string? Viewed(Type owner, EventInfo asked)
    {
        if (Viewed(owner, asked.DeclaringType!, [AbiModel.Snake(asked.Name)]).Select(static one => one.Item.Function!).FirstOrDefault(one => IsSubscription(one, "callback")) is not { } function) return null;
        Used.Add(function);
        return function;
    }

    private static Type? Styled(Type of)
    {
        for (var above = of; above != null; above = above.BaseType) if (above.FullName == ProjectionProfile.Current.Source.Namespace("StyledElement")) return above;
        return null;
    }

    /// <summary>A list of elements: FerroUI writes their handles.</summary>
    public string? Elements(string function, Type returns)
    {
        if (!returns.IsConstructedGenericType || returns.GetGenericTypeDefinition().FullName is not ("System.Collections.Generic.IEnumerable`1" or "System.Collections.Generic.IReadOnlyList`1")) return null;
        var of = returns.GetGenericArguments()[0];
        if (FormOf(of).Form != Form.Element || !model.Functions.TryGetValue(function, out var ps) || ps is not [{ Type: "FerroHandle" }, { Type: "FerroHandle*" }, { Type: "int64_t" }, { Type: "int64_t*" }]) return null;
        Used.Add(function);
        return $"{{ long __count = 0; ulong[] __handles = []; while (true) {{ int __status; fixed (ulong* __buffer = __handles) __status = FerroAbi.{function}(FerroHandle, __buffer, __handles.Length, &__count); if (__count <= __handles.Length) {{ FerroAbi.Check(__status); break; }} __handles = new ulong[__count]; }} "
            + $"return global::System.Array.ConvertAll(__handles[..(int)__count], static __handle => FerroObjects.Take<{format(of)}>(__handle)!); }}";
    }

    private static (string Name, Type Type, bool IsOut) HeldBy(Type owner, string name)
        => owner.GetProperties(BindingFlags.Public | BindingFlags.Instance).FirstOrDefault(p => AbiModel.Snake(p.Name) == name) is { } own ? ("this." + own.Name, own.PropertyType, false)
            : "_" + name == LastPoint && owner.GetMethods().SelectMany(static o => o.GetParameters()).FirstOrDefault(static p => p.ParameterType.Name == "Point") is { } point ? (LastPoint, point.ParameterType, false) : default;

    /// <summary>Several values a function gives, as the object that has them: by its constructor with parameters of their names, or by its properties.</summary>
    private string? Together(Writer w, Queue<AbiParameter> c, Type t)
    {
        // An interface has a class of its name.
        if (t.IsInterface && t.Assembly.GetType($"{t.Namespace}.{t.Name[1..]}") is { IsPublic: true, IsAbstract: false } known && t.IsAssignableFrom(known)) t = known;
        var names = c.Select(static p => p.Name).Where(static n => !n.EndsWith("_capacity", StringComparison.Ordinal) && !n.EndsWith("_length", StringComparison.Ordinal)).ToArray();
        if (names.Any(static n => n.StartsWith("immutable_", StringComparison.Ordinal))) return OneOf(w, c, t, names);
        // Whether the last value is there says a function after it, where the property can have none.
        if (names is [.., _, "present"] && t.GetProperties().Any(p => p.GetSetMethod() != null && Nullable(p.PropertyType) != null && AbiModel.Snake(p.Name) == names[^2])) names = names[..^1];
        if (names.Length == 0 || t.IsPrimitive || names.Length == 1 && (!t.IsClass || c.Peek().Type == "FerroHandle*")) return null;
        var made = Maker(t, names);
        var set = names.Select(n => t.GetProperties(BindingFlags.Public | BindingFlags.Instance).FirstOrDefault(p => p.GetSetMethod() != null && AbiModel.Snake(p.Name) == n)).OfType<PropertyInfo>().ToArray();
        if (made == null && set.Length < names.Length) return null;
        var values = (made?.Take(names.Length).Select(static p => p.ParameterType) ?? set.Select(static p => p.PropertyType)).Select(type => Out(w, c, type, null)).ToArray();
        return values.Contains(null) ? null : made != null ? $"new {format(t)}({string.Join(", ", values)})" : $"new {format(t)} {{ {string.Join(", ", set.Zip(values, static (p, value) => $"{p.Name} = {value}"))} }}";
    }

    /// <summary>The object of a class a function names with its values, by the names of the class and of the parameters of its constructor.</summary>
    private string? OneOf(Writer w, Queue<AbiParameter> c, Type t, string[] names)
    {
        if (t.Assembly.GetExportedTypes().FirstOrDefault(k => k.IsClass && t.IsAssignableFrom(k) && names.All(n => n.StartsWith(AbiModel.Snake(k.Name) + "_", StringComparison.Ordinal))) is not { } type
            || Maker(type, [.. names.Select(n => n[(AbiModel.Snake(type.Name).Length + 1)..])]) is not { } parameters) return null;
        var values = parameters.Take(names.Length).Select(p => Out(w, c, p.ParameterType, null)).ToArray();
        return values.Contains(null) ? null : $"new {format(type)}({string.Join(", ", values)})";
    }

    /// <summary>The parameters of the constructor that takes values of these names, and needs no more. The number of a colour is named as the colour is.</summary>
    private static ParameterInfo[]? Maker(Type t, string[] names)
        => t.GetConstructors().Select(static k => k.GetParameters()).Where(ps => ps.All(static p => p.Name != null) && ps.Skip(names.Length).All(static p => p.IsOptional) && ps.Take(names.Length).Select(static p => AbiModel.Snake(p.Name!)).SequenceEqual(names))
            .MinBy(static ps => ps.Count(static p => !p.IsOptional && p.ParameterType.IsPrimitive && p.Name!.EndsWith("color", StringComparison.OrdinalIgnoreCase)));

    /// <summary>A map of numbers, from the pairs of them.</summary>
    private static string? Paired(Writer w, Type t)
    {
        if (!t.IsGenericType || t.GetGenericTypeDefinition().FullName != "System.Collections.Generic.IReadOnlyDictionary`2" || t.GetGenericArguments().Select(static a => Numbers.GetValueOrDefault(a.FullName ?? "").Cs).ToArray() is not [{ } key, { } value]) return null;
        w.Before.Add("global::FerroUI.DotNet.Interop.FerroSlice __pairs;");
        w.Arguments.Add("&__pairs");
        return $"var __numbers = __pairs.Take<int>(); var __made = new global::System.Collections.Generic.Dictionary<{key}, {value}>(__numbers.Length / 2); for (int i = 0; i < __numbers.Length; i += 2) __made[({key})__numbers[i]] = ({value})__numbers[i + 1]; return __made;";
    }

    /// <summary>What makes a collection of objects that each stand for one member of an enumeration, which has the name of the object and its property: the
    /// collection of the lines of a text by their locations. The expression takes the items, and <c>member</c> is one.</summary>
    public (string Made, Type Members)? OfMembers(Type t)
    {
        if (t.GetConstructors().Select(static k => k.GetParameters() is [var only] ? ListOf(only.ParameterType)?.Item : null).FirstOrDefault(static i => i is { IsClass: true }) is not { } item || item.GetConstructor([]) == null) return null;
        return item.GetProperties(BindingFlags.Public | BindingFlags.Instance).FirstOrDefault(p => p.PropertyType.IsEnum && p.GetSetMethod() != null && p.PropertyType.Name == item.Name + p.Name) is { } property
            ? ($"new {format(item)} {{ {property.Name} = member }}", property.PropertyType) : null;
    }

    /// <summary>The numbers of figures a function draws, for the context a class passes its calls on to, or for the class itself, which is one. What was drawn before
    /// an error is drawn first, as the original draws while it reads.</summary>
    private string Drawn(Type owner, Writer w, string call)
    {
        string context = table.Keeps[owner.FullName!], to = owner.GetInterfaces().Any(i => i.FullName == context) ? "this" : Kept;
        var refusal = table.Refusals.GetValueOrDefault(owner.FullName!) is { } kind ? $"new global::System.{(kind == "Data" ? "IO.InvalidData" : kind)}Exception(__failure.Message)" : "__failure";
        return $"{{ {(to == Kept ? $"global::System.ObjectDisposedException.ThrowIf({Kept} is null, this); " : "")}{string.Concat(w.Before.Select(static s => s + " "))}int __status; {string.Concat(w.Fixed.Select(static s => s + " "))}__status = {call}; "
            + $"var __failure = __status == 0 ? null : global::FerroUI.DotNet.Interop.FerroNative.Failure(__status); if (__status == 0 || __drawn.Count > 0) global::{context[..context.LastIndexOf('.')]}.{table.Recorded[context]}.Draw({to}, __drawn.Take<double>()); if (__failure != null) throw {refusal}; }}";
    }
}
