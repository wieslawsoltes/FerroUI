using System;
using System.Collections.Generic;
using System.Linq;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Text;

namespace FerroUI.Avalonia.Generator;

/// <summary>What a declaration says besides its members: who sees it, nullable annotations, layouts, records and functions of libraries.</summary>
internal sealed partial class ShimEmitter
{
    /// <summary>The words of the sources that are compiled with the packages: what is internal is written when one of them names it.</summary>
    public HashSet<string> Named { get; init; } = [];

    /// <summary>Whether what is written here names a member of a linked source that nobody else does: it has to be taken from there.</summary>
    public bool HasNewNames { get; private set; }

    private void Names(MethodBase m)
    {
        if (m.DeclaringType is { IsVisible: false } owner && GetTypeKey(owner.IsConstructedGenericType ? owner.GetGenericTypeDefinition() : owner) is var key
            && (_kernel.LinkedTypes.Contains(key) || _kernel.DeclaredTypes.Contains(key))) HasNewNames |= Named.Add(NameOf(m));
    }

    /// <summary>Internal types and members that are named and not written, as the API does not say what they do: whoever needs one takes it from the C ABI.</summary>
    public List<string> Unsure { get; } = [];

    /// <summary>Internal types that are named and not written, each with the first thing that is not known of it.</summary>
    public List<(string Type, string Why)> LeftOut { get; } = [];

    private static bool IsInternal(MethodBase m) => m.IsAssembly || m.IsFamilyAndAssembly;
    private static bool IsInternal(Type t) => t.IsNested ? t.IsNestedAssembly || t.IsNestedFamANDAssem || IsInternal(t.DeclaringType!) : t.IsNotPublic;

    /// <summary>A member by the name a source uses: that of the type for a constructor, that of the property for its accessors.</summary>
    private static string NameOf(MethodBase m)
        => m.IsConstructor ? StripArity(m.DeclaringType!.Name) : m.IsSpecialName && m.Name.IndexOf('_') is > 0 and var end && m.Name[..end] is "get" or "set" or "add" or "remove" ? m.Name[(m.Name.IndexOf('_') + 1)..] : m.Name;

    /// <summary>Whether a type is written: what applications see, and what is internal and named, with the type around it.</summary>
    private bool IsWritten(Type t) => IsVisible(t) || _table.Internals.Contains(t.FullName ?? "") || IsInternal(t) && !IsPrivate(t) && (Named.Contains(StripArity(t.Name)) || IsExtended(t)) && !_absent.Contains(t) && (t.DeclaringType is null || IsWritten(t.DeclaringType));

    /// <summary>Whether somebody names a method of a class whose methods are called as if other types had them: the class has no name there.</summary>
    private bool IsExtended(Type t)
        => t is { IsAbstract: true, IsSealed: true } && HasAttr(t, "System.Runtime.CompilerServices.ExtensionAttribute")
            && t.GetMethods(BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Static | BindingFlags.DeclaredOnly).Any(m => HasAttr(m, "System.Runtime.CompilerServices.ExtensionAttribute") && Named.Contains(m.Name));

    /// <summary>The constructor of a structure that is one number or one text: its own values are made by it.</summary>
    private static bool IsNumber(ConstructorInfo c)
        => c.DeclaringType is { IsValueType: true } t && t.GetFields(BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance) is [{ FieldType: { IsPrimitive: true } or { FullName: "System.String" } } only] && c.GetParameters() is [var one] && one.ParameterType == only.FieldType;

    private static bool IsPrivate(Type t) => t.IsNestedPrivate || t.DeclaringType != null && IsPrivate(t.DeclaringType);

    /// <summary>The internal types that exist in the packages, whoever writes them, and those of this assembly that nobody writes.</summary>
    private static readonly HashSet<string> s_present = new(StringComparer.Ordinal);

    /// <summary>The types of which the generator writes a part, and the rest is taken from the source: a guess in them is a member that is taken next.</summary>
    public HashSet<string> Parts { get; init; } = [];

    /// <summary>Those of them of which something is taken: what they do they do here, so that no part of their work is asked of FerroUI beside it, unless the table says that both have the same (<c>mixed</c>).</summary>
    public HashSet<string> Mixed { get; init; } = [];

    /// <summary>Writes a member of a type of which something is taken: one that asks FerroUI is taken as well.</summary>
    private void Own(StringBuilder sb, Type t, string member, Action write)
    {
        int length = sb.Length;
        var used = Binder is { } binder && Mixed.Contains(GetTypeKey(t)) && !_table.Mixed.Contains(t.FullName ?? "") ? binder.Used.ToArray() : null;
        write();
        if (used is null || !sb.ToString(length, sb.Length - length).Contains("FerroAbi.", StringComparison.Ordinal)) return;
        sb.Length = length;
        Binder!.Used.IntersectWith(used);
        Guess(t, member);
    }

    /// <summary>Forgets the types of the packages, which are written once more.</summary>
    public static void Restart() { s_present.Clear(); s_answered.Clear(); }

    /// <summary>The operator a token stands for.</summary>
    public static string OperatorName(string token, int operands)
        => Operators.First(one => one.Value == token && (one.Key is "op_UnaryPlus" or "op_UnaryNegation") == (operands == 1 && token is "+" or "-" && operands == 1)).Key;

    /// <summary>Whether the generator writes a class as one whose object is FerroUI's.</summary>
    public bool IsOwned(string key) => TypeOf(key) is { } type && Binder?.IsOwned(type) == true;

    /// <summary>Whether the generator writes a type as a record.</summary>
    public bool IsRecord(string key) => TypeOf(key) is { } type && IsRecordHere(type);

    private Type? TypeOf(string key) => (_byKey ??= _types.ToLookup(GetTypeKey))[key].FirstOrDefault();
    private ILookup<string, Type>? _byKey;

    /// <summary>Whether nobody needs what an internal type calls so: no class and no interface asks for it, and no source names it.</summary>
    public bool IsUnused(string key, string name)
        => !Named.Contains(name) && TypeOf(key) is { IsVisible: false } type && !IsVisible(type) && type.GetMember(name, BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance | BindingFlags.Static | BindingFlags.DeclaredOnly) is { Length: > 0 } members
            && members.All(static one => one switch
            {
                MethodInfo method => !method.IsVirtual,
                PropertyInfo property => !(property.GetMethod ?? property.SetMethod)!.IsVirtual,
                EventInfo raised => !raised.AddMethod!.IsVirtual,
                _ => true,
            });

    /// <summary>The fields a type has besides those of the source: those of the values the generator writes, none where FerroUI has the object, or null.</summary>
    public IReadOnlyCollection<string>? FieldsOf(string key)
    {
        if (TypeOf(key) is not { } type) return null;
        if (IsBound(type)) return type.IsValueType && !Binder!.IsOwned(type) ? Binder!.Fields(type).Select(static field => field.Name).ToArray() : [];
        return HasFields(type) ? type.GetFields(BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance).Select(static field => field.Name).ToArray() : null;
    }
    private readonly HashSet<Type> _absent = [];

    /// <summary>Whether a type says that it has an interface: all that the interface names exists, and somebody asks for it.</summary>
    private bool IsSaidOf(Type t, Type iface)
        => IsVisible(iface) && iface.GetGenericArguments().All(IsVisible)
            || IsWritten(iface) && iface.GetGenericArguments().All(IsPresent) && (IsInternal(t) || !_kernel.DeclaredTypes.Contains(GetTypeKey(iface.IsConstructedGenericType ? iface.GetGenericTypeDefinition() : iface)) && iface.GetInterfaces().Prepend(iface).All(one => IsVisible(one) || t.BaseType != null && one.IsAssignableFrom(t.BaseType) || IsAnswered(t, one, null)));

    private readonly Dictionary<(Type, Type, MethodInfo?), bool> _answered = [];
    private Type[] _types = [];

    /// <summary>Whether it is known what a type does for an interface, or for one of its members.</summary>
    private bool IsAnswered(Type t, Type iface, MethodInfo? member)
    {
        if (_answered.TryGetValue((t, iface, member), out bool isKnown)) return isKnown;
        _answered[(t, iface, member)] = true;
        return _answered[(t, iface, member)] = Certainly(new StringBuilder(), true, () => EmitMissingInterfaceImplementations(new StringBuilder(), t, "", (iface, member)));
    }

    /// <summary>The internal members of interfaces of the applications that are written: all types of their assembly answer them.</summary>
    private static readonly Dictionary<string, bool> s_answered = new(StringComparer.Ordinal);

    private bool IsAnswered(MethodBase m)
    {
        // What a class leaves open is there when all classes under it say what they do.
        if (m is MethodInfo { IsAbstract: true, DeclaringType: { IsInterface: false } of } && !_kernel.LinkedTypes.Contains(GetTypeKey(of)))
        {
            string slot = $"{m.Module.Name}:{m.MetadataToken}";
            if (s_answered.TryGetValue(slot, out bool isSaid)) return isSaid;
            s_answered[slot] = true;
            return s_answered[slot] = _types.Where(t => t.IsSubclassOf(of) && IsWritten(t) && !_kernel.DeclaredTypes.Contains(GetTypeKey(t)) && !Parts.Contains(GetTypeKey(t)))
                .SelectMany(static t => t.GetMethods(BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance | BindingFlags.DeclaredOnly).Select(one => (Type: t, Answer: one)))
                .Where(one => one.Answer.IsVirtual && one.Answer.Name == m.Name && one.Answer.GetParameters().Length == m.GetParameters().Length)
                .All(one => one.Answer.IsAbstract || (one.Answer.IsSpecialName
                    ? one.Type.GetProperty(NameOf(one.Answer), BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance | BindingFlags.DeclaredOnly) is { } p && Certainly(new StringBuilder(), true, () => EmitProperty(new StringBuilder(), one.Type, p, p.GetMethod, p.SetMethod, p.GetMethod != null, p.SetMethod != null, "", false, false, false, false, []))
                    : Certainly(new StringBuilder(), true, () => EmitMethod(new StringBuilder(), one.Type, one.Answer, "", false, false, false, []))));
        }
        if (m is not MethodInfo { IsAbstract: true, DeclaringType: { IsInterface: true } iface } member || !IsVisible(iface)) return true;
        string key = $"{m.Module.Name}:{m.MetadataToken}";
        if (s_answered.TryGetValue(key, out bool isKnown)) return isKnown;
        if (_kernel.LinkedTypes.Contains(GetTypeKey(iface))) return s_answered[key] = true;
        s_answered[key] = true;
        return s_answered[key] = _types.Where(t => !t.IsInterface && IsWritten(t) && !_kernel.LinkedTypes.Contains(GetTypeKey(t)) && !iface.IsAssignableFrom(t.BaseType) && iface.IsAssignableFrom(t)).All(t => IsAnswered(t, iface, member));
    }

    /// <summary>Whether all that sets a property which applications only read is written: the constructors.</summary>
    private bool IsFilled(Type owner, PropertyInfo p)
        => p.SetMethod is null && (IsCarried(owner, p) || owner.GetConstructors(BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance).Any(c => Lists(owner, c)?.Any(one => one.Property == p) == true || _plain.Constructor(c)?.Body.Contains($"this.{Esc(p.Name)} = ", StringComparison.Ordinal) == true));

    private bool IsPresent(Type t) => t.IsVisible || IsVisible(t) || t.Namespace?.StartsWith("Avalonia", StringComparison.Ordinal) != true || s_present.Contains(GetTypeKey(t.IsConstructedGenericType ? t.GetGenericTypeDefinition() : t));

    /// <summary>Whether something internal has been written: in a linked source, or in one that is here.</summary>
    private bool IsThere(MemberInfo member)
    {
        var owner = member.DeclaringType!.IsConstructedGenericType ? member.DeclaringType.GetGenericTypeDefinition() : member.DeclaringType;
        var key = GetTypeKey(owner);
        if (_kernel.LinkedTypes.Contains(key))
            return member is not MethodInfo { IsSpecialName: false } called || !_kernel.ListedTypes.Contains(key) || _kernel.ExplicitMembers.Contains($"{key}::M_ANY:{called.Name}`{(called.IsGenericMethod ? called.GetGenericArguments().Length : 0)}({called.GetParameters().Length})");
        bool isDeclared = _kernel.DeclaredTypes.Contains(key) || _kernel.DeclaredHere.Contains(key) || Parts.Contains(key);
        bool Has(string name) => _kernel.ExplicitMembers.Contains(name) || _kernel.LeftMembers.Contains(name);
        // What was a field may be a property here.
        if (member is FieldInfo field) return isDeclared && (Has($"{key}::F:{member.Name}") || Has($"{key}::P:{member.Name}")) || IsNamed(field);
        const BindingFlags All = BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance | BindingFlags.Static | BindingFlags.DeclaredOnly;
        var m = owner.GetMethods(All).Cast<MethodBase>().Concat(owner.GetConstructors(All)).First(one => one.MetadataToken == member.MetadataToken);
        if (!isDeclared) return IsWrittenHere(owner, m);
        if (m is ConstructorInfo made) return Has(ConstructorKey(owner, made)) || IsWrittenHere(owner, m);
        if (m.IsSpecialName && NameOf(m) is var property && property != m.Name) return Has($"{key}::P:{property}") || IsWrittenHere(owner, m);
        return IsWrittenHere(owner, m) || Has($"{key}::M:{m.Name}`{(m.IsGenericMethod ? m.GetGenericArguments().Length : 0)}({string.Join(",", m.GetParameters().Select(p => RuntimeKernelIndex.NormalizeType(FormatType(p.ParameterType))))})");
    }

    private readonly Dictionary<MethodBase, bool> _writtenHere = [];

    /// <summary>Whether a member that is not public is known, and is written with the others of its type.</summary>
    private bool IsWrittenHere(Type owner, MethodBase m)
    {
        if (_types.Length == 0 || owner.Module != _types[0].Module || !IsWritten(owner) || !IsMemberVisible(m) || m.IsSpecialName && m.Name.StartsWith("add_", StringComparison.Ordinal) | m.Name.StartsWith("remove_", StringComparison.Ordinal)) return false;
        if (_writtenHere.TryGetValue(m, out bool isKnown)) return isKnown;
        _writtenHere[m] = true;
        bool isStruct = owner is { IsValueType: true, IsEnum: false };
        return _writtenHere[m] = Certainly(new StringBuilder(), true, () =>
        {
            if (m is ConstructorInfo made) EmitConstructor(new StringBuilder(), owner, made, "", isStruct, false);
            else if (m.IsSpecialName && owner.GetProperty(NameOf(m), BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance | BindingFlags.Static | BindingFlags.DeclaredOnly) is { } p)
                EmitProperty(new StringBuilder(), owner, p, p.GetGetMethod(true), p.GetSetMethod(true), p.GetGetMethod(true) == m, p.GetSetMethod(true) == m, "", owner.IsInterface, isStruct, false, false, []);
            else EmitMethod(new StringBuilder(), owner, (MethodInfo)m, "", owner.IsInterface, isStruct, false, []);
        });
    }

    /// <summary>What an internal type names has to exist too: those with a part nobody knows go, then those that named them.</summary>
    private void FindPresent(IReadOnlyCollection<Type> types)
    {
        _types = [.. types];
        s_present.UnionWith(_kernel.DeclaredTypes);
        var written = types.Where(t => !t.IsVisible && !IsCompilerGenerated(t) && !_kernel.DeclaredTypes.Contains(GetTypeKey(t)) && IsWritten(t)).ToList();
        s_present.UnionWith(written.Select(GetTypeKey));
        for (int before = -1; before != _absent.Count;)
        {
            before = _absent.Count;
            foreach (var t in written.Where(t => !_absent.Contains(t) && !Parts.Contains(GetTypeKey(t))))
                if (!Certainly(new StringBuilder(), true, () => EmitType(new StringBuilder(), t, ""))) { _absent.Add(t); s_present.Remove(GetTypeKey(t)); }
        }
    }

    /// <summary>Writes something internal, or leaves it out when a part of it would be a guess: nobody hears of a wrong one, the compiler hears of a missing one.</summary>
    private bool Certainly(StringBuilder sb, bool isInternal, Action write)
    {
        if (!isInternal) { write(); return true; }
        var (length, guesses, types, members) = (sb.Length, Guessed.Count, EmittedTypes, EmittedMembers);
        var (used, unbound) = (Binder?.Used.ToArray(), Binder?.Unbound.Count ?? 0);
        write();
        if (Guessed.Count == guesses && (Binder is null || Binder.Unbound.Count == unbound)) return true;
        Unsure.AddRange(Guessed.Skip(guesses));
        Guessed.RemoveRange(guesses, Guessed.Count - guesses);
        if (Binder is { } binder)
        {
            Unsure.AddRange(binder.Unbound.Skip(unbound).Select(static text => text.Split(':')[0]));
            binder.Unbound.RemoveRange(unbound, binder.Unbound.Count - unbound);
            binder.Used.IntersectWith(used!);
        }
        (sb.Length, EmittedTypes, EmittedMembers) = (length, types, members);
        return false;
    }

    /// <summary>How much of what is written is a guess, without writing it.</summary>
    private int GuessesOf(Action write)
    {
        var known = (Guessed.Count, EmittedTypes, EmittedMembers, Unbound: Binder?.Unbound.Count ?? 0, Used: Binder?.Used.ToArray());
        write();
        int count = Guessed.Count - known.Count + (Binder?.Unbound.Count ?? 0) - known.Unbound;
        Guessed.RemoveRange(known.Count, Guessed.Count - known.Count);
        (EmittedTypes, EmittedMembers) = (known.EmittedTypes, known.EmittedMembers);
        Binder?.Unbound.RemoveRange(known.Unbound, Binder.Unbound.Count - known.Unbound);
        Binder?.Used.IntersectWith(known.Used!);
        return count;
    }

    /// <summary>Whether FerroUI has the value of a property of an element: nobody sets it in .NET.</summary>
    private bool IsRead(Type t, PropertyInfo p)
    {
        bool isRead = false;
        if (Binder is { } binder && binder.FormOf(t).Form == Form.Element && !_table.Idle.Contains($"{t.FullName}.{p.Name}")) GuessesOf(() => isRead = binder.Getter(t, p) != null);
        return isRead;
    }

    private bool IsMissable(MethodBase m) => IsInternal(m) && !_table.Internals.Contains($"{m.DeclaringType!.FullName}.{m.Name}");

    /// <summary>Whether all of an internal type is known: it is not written at all otherwise, nor what is within it.</summary>
    private bool IsWhole(Type t) => (!IsInternal(t) || Certainly(new StringBuilder(), true, () => EmitType(new StringBuilder(), t, ""))) && (t.DeclaringType is null || IsWhole(t.DeclaringType));

    /// <summary>The member of a source that is written to see whether it is the same.</summary>
    private string? _looked;

    /// <summary>Whether a source has a member that this writes for it: what it is, not what the API says of it, decides then.</summary>
    private bool IsLeft(MemberInfo member)
    {
        if (_looked is null && _kernel.DeclaredHere.Count == 0 || member.DeclaringType is not { IsConstructedGenericType: false } owner) return false;
        var type = GetTypeKey(owner);
        if (_looked?.StartsWith(type + "::", StringComparison.Ordinal) != true && !_kernel.DeclaredHere.Contains(type)) return false;
        return KeyOf(type, member) is { } key && IsLeft(key);
    }

    private bool IsLeft(string key) => key == _looked || _kernel.Declarations.Contains(key);

    /// <summary>For a constructor of a source: whether the source has a field or a property with the value it begins with.</summary>
    private Func<string, bool>? IsSaid(ConstructorInfo c)
    {
        if (!IsLeft(c)) return null;
        var (type, isPart) = (GetTypeKey(c.DeclaringType!), IsPart(c.DeclaringType!));
        return name => isPart ? !_kernel.Declarations.Contains($"{type}::P:{name}") && !_kernel.Declarations.Contains($"{type}::F:{name}") : _kernel.ExplicitMembers.Contains($"{type}::P:{name}") || _kernel.ExplicitMembers.Contains($"{type}::F:{name}");
    }

    /// <summary>The name of a member in the kernel (<see cref="RuntimeKernelIndex.Keys"/>), of an accessor that of its property.</summary>
    private string? KeyOf(string type, MemberInfo member) => member switch
    {
        FieldInfo => $"{type}::F:{member.Name}",
        PropertyInfo => $"{type}::P:{member.Name}",
        EventInfo => $"{type}::E:{member.Name}",
        ConstructorInfo made => ConstructorKey(made.DeclaringType!, made),
        MethodInfo { IsSpecialName: true } accessor when NameOf(accessor) is var name && name != accessor.Name => $"{type}::{(accessor.Name[0] is 'g' or 's' ? "P" : "E")}:{name}",
        MethodInfo { IsSpecialName: false } m when !m.Name.Contains('.') => $"{type}::M:{m.Name}`{(m.IsGenericMethod ? m.GetGenericArguments().Length : 0)}({string.Join(",", m.GetParameters().Select(p => RuntimeKernelIndex.NormalizeType(FormatType(p.ParameterType))))})",
        _ => null,
    };

    /// <summary>Whether only a part of a type is written here: the source has the type, which nobody else sees, which is whole there or of which not all is known.</summary>
    private bool IsPart(Type t) => IsPrivate(t) || _kernel.LinkedTypes.Contains(GetTypeKey(t)) || IsAbsent(t);

    private bool IsAbsent(Type t) => _absent.Contains(t) || t.DeclaringType != null && IsAbsent(t.DeclaringType);

    /// <summary>Whether a source alone says what a type is, as not all of it is known.</summary>
    public bool IsAbsent(Assembly assembly, string type) => assembly.GetType(type) is { } known && IsAbsent(known);

    /// <summary>The members of a type by their names in the kernel, with the code each has and how it is written.</summary>
    private IEnumerable<(string Key, MethodBase?[] Code, Action<StringBuilder, string> Write)> MembersOf(Type type)
    {
        const BindingFlags All = BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance | BindingFlags.Static | BindingFlags.DeclaredOnly;
        var (key, isStruct) = (GetTypeKey(type), type is { IsValueType: true, IsEnum: false });
        // The fields of a structure lie in the order of one source.
        foreach (var f in type.GetFields(All).Where(f => (!isStruct || f.IsStatic) && !IsBound(type) && !IsCompilerGenerated(f)))
            yield return ($"{key}::F:{f.Name}", [], (sb, indent) => EmitField(sb, type, f, indent, false));
        foreach (var c in type.GetConstructors(All).Where(static c => !c.IsStatic)) yield return (ConstructorKey(type, c), [c], (sb, indent) => EmitConstructor(sb, type, c, indent, isStruct, false));
        foreach (var p in type.GetProperties(All).Where(p => p.GetIndexParameters().Length == 0 && !p.Name.Contains('.') && !(isStruct && IsPart(type) && type.GetField($"<{p.Name}>k__BackingField", All) != null)))
            yield return ($"{key}::P:{p.Name}", type.GetField($"<{p.Name}>k__BackingField", All) != null ? [] : [p.GetMethod, p.SetMethod], (sb, indent) =>
            {
                var (gets, sets) = (p.GetMethod is { } g && IsMemberVisible(g), p.SetMethod is { } s && IsMemberVisible(s));
                if (gets || sets) EmitProperty(sb, type, p, p.GetMethod, p.SetMethod, gets, sets, indent, type.IsInterface, isStruct, false, false, []);
            });
        foreach (var e in type.GetEvents(All).Where(static e => !e.Name.Contains('.')))
            yield return ($"{key}::E:{e.Name}", IsCompilerGenerated(e.AddMethod!) ? [] : [e.AddMethod, e.RemoveMethod], (sb, indent) => EmitEvent(sb, type, e, e.AddMethod!, indent, type.IsInterface, isStruct, false, false, []));
        foreach (var m in type.GetMethods(All).Where(m => !m.Name.Contains('.') && !m.Name.StartsWith('<')))
        {
            var types = string.Join(",", m.GetParameters().Select(p => RuntimeKernelIndex.NormalizeType(FormatType(p.ParameterType))));
            if (m.Name is "op_Implicit" or "op_Explicit") yield return ($"{key}::CONV:{m.Name}:{RuntimeKernelIndex.NormalizeType(FormatType(m.ReturnType))}({types})", [m], (sb, indent) => EmitConversionOperator(sb, type, m, indent));
            else if (m.IsSpecialName && Operators.TryGetValue(m.Name, out var sign)) yield return ($"{key}::OP:{sign}({types})", [m], (sb, indent) => EmitOperator(sb, type, m, sign, indent));
            else if (!m.IsSpecialName) yield return (KeyOf(key, m)!, [m], (sb, indent) => EmitMethod(sb, type, m, indent, type.IsInterface, isStruct, false, []));
        }
        // What only an interface asks for.
        if (type.IsInterface) yield break;
        foreach (var iface in type.GetInterfaces().Where(iface => IsPart(type) || GetDirectInterfaces(type).Contains(iface) && IsSaidOf(type, iface)))
        {
            var name = RuntimeKernelIndex.NormalizeType(FormatType(iface));
            MethodInfo? Own(MethodInfo? asked) => asked is null ? null : Only(type, asked);
            foreach (var p in iface.GetProperties(BindingFlags.Public | BindingFlags.Instance | BindingFlags.DeclaredOnly).Where(p => p.GetIndexParameters().Length == 0))
                if ((Own(p.GetMethod), Own(p.SetMethod)) is var (get, set) && (get ?? set) != null)
                    yield return ($"{key}::EXPLICIT:P:{name}.{p.Name}", [get, set], (sb, indent) => EmitMissingInterfaceImplementations(sb, type, indent, (iface, p.GetMethod ?? p.SetMethod)));
            foreach (var asked in iface.GetMethods(BindingFlags.Public | BindingFlags.Instance | BindingFlags.DeclaredOnly).Where(static m => !m.IsSpecialName).GroupBy(static m => (m.Name, m.GetParameters().Length)).Where(static same => same.Count() == 1).Select(static same => same.First()))
                if (Own(asked) is { } own)
                    yield return ($"{key}::EXPLICIT:M:{name}.{asked.Name}`{(asked.IsGenericMethod ? asked.GetGenericArguments().Length : 0)}({asked.GetParameters().Length})", [own], (sb, indent) => EmitMissingInterfaceImplementations(sb, type, indent, (iface, asked)));
        }
    }

    /// <summary>Writes the members of a type that its source leaves to this, where the rest of it is the source's.</summary>
    private void EmitPart(StringBuilder sb, Type t, string indent)
    {
        if (!_kernel.DeclaredHere.Any(known => known.StartsWith(GetTypeKey(t), StringComparison.Ordinal))) return;
        var own = t.GetGenericArguments()[(t.DeclaringType?.GetGenericArguments().Length ?? 0)..];
        int at = sb.Length;
        sb.AppendLine($"{indent}{(NeedsUnsafe(t) ? "unsafe " : "")}partial {(t.IsValueType ? "struct" : "class")} {Esc(StripArity(t.Name))}{(own.Length == 0 ? "" : $"<{string.Join(", ", own.Select(static one => one.Name))}>")}").AppendLine($"{indent}{{");
        int begins = sb.Length;
        foreach (var nested in t.GetNestedTypes(BindingFlags.Public | BindingFlags.NonPublic).Where(static nt => !IsCompilerGenerated(nt) && !nt.IsEnum && !nt.IsInterface)) EmitPart(sb, nested, indent + "    ");
        foreach (var (key, _, write) in MembersOf(t)) if (_kernel.Declarations.Contains(key)) write(sb, indent + "    ");
        if (sb.Length == begins) sb.Length = at;
        else sb.AppendLine($"{indent}}}");
    }

    /// <summary>The members among <paramref name="known"/> that this writes as they are, with what it writes: they say something of the API in other words, keep a value, give it or pass a call on
    /// without looking at it first (<see cref="PlainCode"/>), or are for derived classes to write. Nobody has to write or to take them.</summary>
    /// <param name="known">Their names in the kernel (<see cref="RuntimeKernelIndex.Keys"/>).</param>
    public Dictionary<string, string> WrittenToo(IReadOnlySet<string> known, Assembly assembly)
    {
        FindPresent(assembly.GetTypes());
        int unsure = Unsure.Count;
        var written = new Dictionary<string, string>(StringComparer.Ordinal);
        foreach (var type in known.Select(static key => key[..key.IndexOf("::", StringComparison.Ordinal)]).Distinct().Select(name => assembly.GetType(name)).OfType<Type>().Where(t => IsPart(t) ? !t.IsInterface && !t.IsEnum && IsAround(t) : IsWritten(t) && IsWhole(t)))
        {
            var sb = new StringBuilder();
            foreach (var (name, code, write) in MembersOf(type).Where(one => known.Contains(one.Key)).ToArray())
            {
                bool isTaken = _kernel.ExplicitMembers.Remove(name);
                sb.Clear();
                _looked = name;
                bool isKnown = Certainly(sb, true, () => write(sb, ""));
                if (isTaken) _kernel.ExplicitMembers.Add(name);
                var text = sb.Replace(Mark, "").ToString().Trim();
                if (isKnown && text.Length > 0 && code.OfType<MethodBase>().All(m => m.IsAbstract || (m is ConstructorInfo made ? _plain.Constructor(made, IsSaid(made)) is { } plain ? $"{plain.Chained} {plain.Body}" : null : _plain.Body(m)) is { } body && !_plain.Decides && text.Contains(body, StringComparison.Ordinal))
                    && !(code.Length == 0 && name.Contains("::P:", StringComparison.Ordinal) && (text.Contains("=>", StringComparison.Ordinal) || text.Contains("} =", StringComparison.Ordinal)))) written[name] = text;
                _looked = null;
            }
        }
        // They are there, whether this knows them or not.
        Unsure.RemoveRange(unsure, Unsure.Count - unsure);
        return written;
    }

    /// <summary>Whether the types around one are there, so that a part of it is.</summary>
    private bool IsAround(Type t) => t.DeclaringType is null ? IsWritten(t) || _absent.Contains(t) : IsAround(t.DeclaringType);

    // ---- Nullable annotations ----------------------------------------------------------------------------------------------

    /// <summary>The annotations of the types of a signature: one for all of them, or one for each in the order they are written.</summary>
    private sealed class Nullables(object? value)
    {
        private readonly byte _all = value as byte? ?? 0;
        private readonly byte[]? _each = (value as IReadOnlyCollection<CustomAttributeTypedArgument>)?.Select(static one => (byte)one.Value!).ToArray();
        private int _at;

        public byte Next() => _each is null ? _all : _at < _each.Length ? _each[_at++] : (byte)0;
        public string Mark() => Next() == 2 ? "?" : "";
    }

    private static object? Annotation(IList<CustomAttributeData> attributes, string name)
        => attributes.FirstOrDefault(a => a.AttributeType.Name == name)?.ConstructorArguments[0].Value;

    /// <summary>The annotations something has itself, or those that hold around it: in a method, its type and the types around that.</summary>
    private static Nullables NullablesOf(IList<CustomAttributeData> own, MemberInfo? around)
    {
        var value = Annotation(own, "NullableAttribute");
        for (; value is null && around != null; around = around.DeclaringType) value = Annotation(SafeCustomAttributes(around), "NullableContextAttribute");
        return new(value);
    }

    /// <summary>In an override the annotation of a type parameter of the method would mean another type.</summary>
    private bool _isOverride;

    private string TypeOf(ParameterInfo p) => FormatType(p.ParameterType, NullablesOf(SafeCustomAttributes(p), p.Member));
    private string TypeOf(PropertyInfo p) => FormatType(p.PropertyType, NullablesOf(SafeCustomAttributes(p), p.DeclaringType));
    private string TypeOf(FieldInfo f) => FormatType(f.FieldType, NullablesOf(SafeCustomAttributes(f), f.DeclaringType));
    private string TypeOf(EventInfo e) => FormatType(e.EventHandlerType!, NullablesOf(SafeCustomAttributes(e), e.DeclaringType));

    // ---- Layouts, records, functions of libraries --------------------------------------------------------------------------

    /// <summary>The attribute of a type whose fields lie another way than the compiler would lay them.</summary>
    private static string? Layout(Type t)
    {
        if (t.IsInterface || t.IsEnum || t.StructLayoutAttribute is not { } layout) return null;
        bool isUsual = layout.Value == (t.IsValueType ? LayoutKind.Sequential : LayoutKind.Auto);
        int size = layout.Size == 1 && t.GetFields(BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance).Length == 0 ? 0 : layout.Size;
        bool isWide = layout.CharSet is CharSet.Unicode or CharSet.Auto;
        if (isUsual && size == 0 && layout.Pack is 0 or 8 && !isWide) return null;
        const string Space = "global::System.Runtime.InteropServices.";
        return $"[{Space}StructLayout({Space}LayoutKind.{layout.Value}{(layout.Pack is 0 or 8 ? "" : $", Pack = {layout.Pack}")}{(size == 0 ? "" : $", Size = {size}")}{(isWide ? $", CharSet = {Space}CharSet.{layout.CharSet}" : "")})]";
    }

    /// <summary>The fields a struct is made of when its layout is what it is for: a public one says so, or the layout itself.</summary>
    private bool HasFields(Type t)
        => t is { IsValueType: true, IsEnum: false } && !IsBound(t) && t.GetFields(BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance) is { Length: > 0 } fields
            && fields.All(static f => !f.Name.StartsWith('<')) && (fields.Any(static f => f.IsPublic) || Layout(t) != null);

    /// <summary>A field that is a row of values in place: `fixed byte Name[16]`.</summary>
    private string? Row(FieldInfo f, string visibility)
        => SafeCustomAttributes(f).FirstOrDefault(static a => a.AttributeType.Name == "FixedBufferAttribute") is { } row
            ? $"{visibility} unsafe fixed {FormatType((Type)row.ConstructorArguments[0].Value!)} {Esc(f.Name)}[{row.ConstructorArguments[1].Value}];" : null;

    /// <summary>Whether a type is written as a record: the compiler makes its members then. Those that are written by hand decide it for the rest. A class is one
    /// also where the original has fields of its own for its properties: here these have what the class holds.</summary>
    private bool IsRecordHere(Type t)
        => _kernel.Records.Contains(GetTypeKey(t)) || IsRecord(t) && Scope(t) != null || IsRecord(t) && !_kernel.DeclaredTypes.Contains(GetTypeKey(t))
            && (t.IsClass && !IsBound(t) || t.GetFields(BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance | BindingFlags.DeclaredOnly).All(static f => f.IsPublic || f.Name.StartsWith('<')));

    /// <summary>A function of a library.</summary>
    private bool EmitImport(StringBuilder sb, MethodInfo m, string indent)
    {
        if ((m.Attributes & MethodAttributes.PinvokeImpl) == 0 || SafeCustomAttributes(m).FirstOrDefault(static a => a.AttributeType.Name == "DllImportAttribute") is not { } import) return false;
        sb.AppendLine(indent + FormatAttribute(import));
        if (SafeCustomAttributes(m.ReturnParameter).FirstOrDefault(static a => a.AttributeType.Name == "MarshalAsAttribute") is { } marshals) sb.AppendLine($"{indent}[return: {FormatAttribute(marshals)[1..]}");
        sb.AppendLine($"{indent}{GetMethodVisibility(m)} static extern {TypeOf(m.ReturnParameter)} {Esc(m.Name)}({FormatParameters(m.GetParameters())});");
        return true;
    }

    private void EmitAttributes(StringBuilder sb, MemberInfo member, string indent)
    {
        foreach (var attribute in SafeCustomAttributes(member).Where(IsSaid)) sb.AppendLine(indent + FormatAttribute(attribute));
    }

    /// <summary>What the compiler says to older ones with an attribute it says again by itself.</summary>
    private static bool IsSaid(CustomAttributeData attribute)
        => attribute.AttributeType.FullName is { } name && (AttributeCheck.IsWritten(name) || name == "System.Runtime.InteropServices.MarshalAsAttribute")
            && !(name == "System.ObsoleteAttribute" && attribute.ConstructorArguments is [{ Value: string text }, ..] && (text.StartsWith("Types with embedded references", StringComparison.Ordinal) || text.StartsWith("Constructors of types with required members", StringComparison.Ordinal)));

    // ---- Interfaces --------------------------------------------------------------------------------------------------------

    /// <summary>What an interface does itself for those that do not: said in other words of the API, or a guess.</summary>
    private string DefaultOf(Type owner, MethodInfo m)
    {
        if (_plain.Body(m) is { } said) return Official(said);
        Guess(owner, Signature(m));
        return FormatDefaultBody(m);
    }

    /// <summary>What a type does for a member of an interface that is no member of its own.</summary>
    private string? OnlyFor(Type owner, MethodInfo asked) => Only(owner, asked) is { } own && _plain.Body(own) is { } body ? Official(body) : null;

    /// <summary>The member that answers one of an interface and nobody else sees: its name begins with that of the interface.</summary>
    private MethodInfo? Only(Type owner, MethodInfo asked)
        => owner.GetMethods(BindingFlags.NonPublic | BindingFlags.Instance | BindingFlags.DeclaredOnly).FirstOrDefault(m => m.IsPrivate && m.Name.EndsWith("." + asked.Name, StringComparison.Ordinal) && m.GetParameters().Length == asked.GetParameters().Length
            && RuntimeKernelIndex.NormalizeType(m.Name[..^(asked.Name.Length + 1)]) == RuntimeKernelIndex.NormalizeType(FormatType(asked.DeclaringType!)));
}
