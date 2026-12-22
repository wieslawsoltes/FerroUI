using System;
using System.Collections.Generic;
using System.Collections.Immutable;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Reflection.Metadata;
using System.Reflection.Metadata.Ecma335;
using System.Reflection.PortableExecutable;

namespace FerroUI.Avalonia.Generator;

/// <summary>Members of the official assemblies that only say something of the public API in other words: a constant, a call of
/// another member, a cast. Their code is a line without a branch over members that applications could call too, so it is a fact
/// of the API as the default of a property is. Anything else has no answer here.</summary>
internal sealed class PlainCode(Func<Type, string> format, Func<string, string> escape, Func<object?, Type, string> literal, Func<Type, bool> keeps)
{
    private readonly Dictionary<string, (PEReader Image, MetadataReader Reader)> _images = new(StringComparer.Ordinal);

    private (PEReader Image, MetadataReader Reader) Open(Assembly assembly)
    {
        if (_images.TryGetValue(assembly.Location, out var known)) return known;
        var image = new PEReader(File.OpenRead(assembly.Location));
        return _images[assembly.Location] = (image, image.GetMetadataReader());
    }

    private sealed class NotPlain : Exception;
    private sealed record Value(string Text, Type? Type, bool IsThis = false, bool IsAtom = true, object? Constant = null)
    {
        /// <summary>Whether it is where a value lies: what its members are called on.</summary>
        public bool IsPlace { get; init; }

        /// <summary>The items of an array that is being filled.</summary>
        public string[]? Items { get; init; }
        /// <summary>A parameter by reference, which can only be given on.</summary>
        public bool IsReference { get; init; }
    }

    private static readonly Dictionary<string, string> Operators = new(StringComparer.Ordinal)
    {
        ["op_Addition"] = "+", ["op_Subtraction"] = "-", ["op_Multiply"] = "*", ["op_Division"] = "/", ["op_Equality"] = "==", ["op_Inequality"] = "!=",
    };

    /// <summary>The body of a method, or null when it is not plain.</summary>
    public string? Body(MethodBase method)
    {
        try
        {
            var steps = Read(method, out var result);
            if (method is MethodInfo { ReturnType.FullName: not "System.Void" } returning)
                return steps.Count == 0 ? $"=> {As(result!, returning.ReturnType)};" : $"{{ {string.Concat(steps.Select(static s => s + "; "))}return {As(result!, returning.ReturnType)}; }}";
            return "{ " + string.Concat(steps.Select(static s => s + "; ")) + "}";
        }
        catch (Exception e) when (e is NotPlain or BadImageFormatException or NotSupportedException or FileNotFoundException or TypeLoadException or IndexOutOfRangeException or InvalidOperationException) { return null; }
    }

    /// <summary>The exception a method makes itself, when it makes one kind only and leaves the argument that is nothing aside.</summary>
    public string? Exception(MethodBase method)
    {
        var made = Exceptions(method).Select(static one => one.Name).ToHashSet(StringComparer.Ordinal);
        made.Remove("ArgumentNullException");
        return made.Count == 1 ? made.First() : null;
    }

    /// <summary>Whether a method refuses to be given nothing for one of its parameters.</summary>
    public bool NeedsArgument(MethodBase method, string? name) => Exceptions(method).Contains(("ArgumentNullException", name ?? ""));

    /// <summary>The exceptions of other assemblies a method makes and throws, each with the text it is given.</summary>
    private HashSet<(string Name, string Text)> Exceptions(MethodBase method)
    {
        var made = new HashSet<(string, string)>();
        var (image, reader) = Open(method.DeclaringType!.Assembly);
        var at = reader.GetMethodDefinition((MethodDefinitionHandle)MetadataTokens.EntityHandle(method.MetadataToken)).RelativeVirtualAddress;
        if (at == 0) return made;
        var bytes = image.GetMethodBody(at).GetILBytes() ?? [];
        for (int i = 0; i + 5 < bytes.Length; i++)
        {
            // A constructor of another assembly, and the throw that follows it.
            if (bytes[i] != 0x73 || bytes[i + 4] != 0x0A || bytes[i + 5] != 0x7A || (BitConverter.ToInt32(bytes, i + 1) & 0xFFFFFF) > reader.GetTableRowCount(TableIndex.MemberRef)) continue;
            var parent = reader.GetMemberReference((MemberReferenceHandle)MetadataTokens.EntityHandle(BitConverter.ToInt32(bytes, i + 1))).Parent;
            if (parent.Kind != HandleKind.TypeReference) continue;
            var text = i >= 5 && bytes[i - 5] == 0x72 && bytes[i - 1] == 0x70 ? reader.GetUserString((UserStringHandle)MetadataTokens.Handle(BitConverter.ToInt32(bytes, i - 4))) : "";
            made.Add((reader.GetString(reader.GetTypeReference((TypeReferenceHandle)parent).Name), text));
        }
        return made;
    }

    private string? _chained;

    /// <summary>The call of the other constructor a constructor begins with, and its body. What it sets are properties.</summary>
    public (string Chained, string Body)? Constructor(ConstructorInfo c)
    {
        var body = Body(c);
        return body == null ? null : (_chained ?? "", body);
    }

    private List<string> Read(MethodBase method, out Value? result)
    {
        _chained = null;
        if (method.IsAbstract || method.DeclaringType!.IsGenericType || method.IsGenericMethod || method.IsStatic && method.DeclaringType.IsValueType && method.Name is not ("op_Implicit" or "op_Explicit")) throw new NotPlain();
        var (image, reader) = Open(method.DeclaringType.Assembly);
        var definition = reader.GetMethodDefinition((MethodDefinitionHandle)MetadataTokens.EntityHandle(method.MetadataToken));
        if (definition.RelativeVirtualAddress == 0) throw new NotPlain();
        var body = image.GetMethodBody(definition.RelativeVirtualAddress);
        if (body.ExceptionRegions.Length > 0) throw new NotPlain();
        var code = body.GetILReader();
        var locals = new Dictionary<int, Value>();
        var stack = new Stack<Value>();
        var steps = new List<string>();
        var parameters = method.GetParameters();
        result = null;
        while (code.RemainingBytes > 0)
        {
            int op = code.ReadByte();
            if (op == 0xFE) op = 0xFE00 | code.ReadByte();
            switch (op)
            {
                case 0x00: break;
                case >= 0x02 and <= 0x05: stack.Push(Argument(op - 0x02)); break;
                case 0x0E: stack.Push(Argument(code.ReadByte())); break;
                // A value put aside, and asked for a default: `given ?? Default`.
                case >= 0x0A and <= 0x0D: locals[op - 0x0A] = stack.Pop(); break;
                case >= 0x06 and <= 0x09: stack.Push(locals.TryGetValue(op - 0x06, out var kept) ? kept : throw new NotPlain()); break;
                case 0x12 or 0x0F:
                    int place = code.ReadByte();
                    // A member of an argument that is a value.
                    if (op == 0x0F && Argument(place) is { Type.Name: not "Nullable`1" } argument) { stack.Push(argument with { IsPlace = true }); break; }
                    stack.Push(Defaulted(op == 0x0F ? Argument(place) : locals.TryGetValue(place, out var asideValue) ? asideValue : throw new NotPlain(), op, place));
                    break;
                case 0x14: stack.Push(new("null", null)); break;
                case >= 0x15 and <= 0x1E: stack.Push(Number(op - 0x16)); break;
                case 0x1F: stack.Push(Number(code.ReadSByte())); break;
                case 0x20: stack.Push(Number(code.ReadInt32())); break;
                case 0x23: stack.Push(new(literal(code.ReadDouble(), typeof(double)), null)); break;
                case 0x72: stack.Push(new(literal(reader.GetUserString((UserStringHandle)MetadataTokens.Handle(code.ReadInt32())), typeof(string)), null)); break;
                case 0x26: steps.Add(stack.Pop().Text); break;
                case 0x2A:
                    if (code.RemainingBytes > 0 || stack.Count > 1) throw new NotPlain();
                    if (stack.Count == 1) result = stack.Pop();
                    if (result?.Text.Length == 0) throw new NotPlain();
                    return steps;
                case 0x28 or 0x6F: Call(method, Method(method, reader, code.ReadInt32()), op == 0x28, stack, steps); break;
                case 0x73:
                    var made = Method(method, reader, code.ReadInt32());
                    if (made is not ConstructorInfo { IsPublic: true } || !Usable(made.DeclaringType!)) throw new NotPlain();
                    stack.Push(new($"new {format(made.DeclaringType!)}({Arguments(made, stack)})", made.DeclaringType));
                    break;
                case 0x74:
                    var target = TypeOf(method, reader, code.ReadInt32());
                    var cast = stack.Pop();
                    stack.Push(new($"({format(target)}){Atom(cast)}", target, IsAtom: false));
                    break;
                case 0x75:
                    var asked = TypeOf(method, reader, code.ReadInt32());
                    stack.Push(new($"({Atom(stack.Pop())} as {format(asked)})", asked));
                    break;
                case 0x7E: stack.Push(Static(method, reader, code.ReadInt32())); break;
                case 0x7D: Store(method, reader, code.ReadInt32(), stack, steps); break;
                case 0x7B: stack.Push(Load(method, reader, code.ReadInt32(), stack.Pop())); break;
                case 0x6C: stack.Push(new($"(double){Atom(stack.Pop())}", null, IsAtom: false)); break;
                case 0x8C: // box: C# does it, but for the type a number has
                    var boxed = TypeOf(method, reader, code.ReadInt32());
                    var bare = stack.Pop();
                    stack.Push(bare.Constant != null || bare.Type != null && bare.Type != boxed ? new($"({format(boxed)}){As(bare, boxed)}", boxed, IsAtom: false) : bare);
                    break;
                case 0x58 or 0x59 or 0x5A or 0x5B:
                    var (right, left) = (stack.Pop(), stack.Pop());
                    stack.Push(new($"{Atom(left)} {"+-*/"[op - 0x58]} {Atom(right)}", left.Type ?? right.Type, IsAtom: false));
                    break;
                case 0x65: var positive = stack.Pop(); stack.Push(new($"-{Atom(positive)}", positive.Type, IsAtom: false)); break;
                // An array and what is in it.
                case 0x8D:
                    var item = TypeOf(method, reader, code.ReadInt32());
                    if (stack.Pop().Constant is not int length) throw new NotPlain();
                    stack.Push(new($"new {format(item)}[{length}]", item.MakeArrayType()) { Items = new string[length] });
                    break;
                case 0xA2:
                    var (put, index, array) = (stack.Pop(), stack.Pop(), stack.Pop());
                    if (array.Items is not { } items || index.Constant is not int slot) throw new NotPlain();
                    items[slot] = As(put, array.Type!.GetElementType()!);
                    if (slot == items.Length - 1) Filled(stack, array);
                    break;
                // An object that is made and then set.
                case 0x25:
                    var twice = stack.Pop();
                    // Something is put in it: it has no text before all of it is.
                    if (twice.Items != null) twice = twice with { Text = "" };
                    if (twice.Items == null && !twice.IsThis && twice.Text.StartsWith("new ", StringComparison.Ordinal))
                    {
                        steps.Add($"var made{steps.Count} = {twice.Text}");
                        twice = twice with { Text = $"made{steps.Count - 1}" };
                    }
                    else if (twice.Items == null && twice.Text.Contains('(')) throw new NotPlain();
                    stack.Push(twice); stack.Push(twice);
                    break;
                default: throw new NotPlain();
            }
        }
        throw new NotPlain();

        // call HasValue; brtrue L; <default>; br M; L: load again; call GetValueOrDefault; M:
        Value Defaulted(Value given, int load, int place)
        {
            if (given.Type is not { Name: "Nullable`1" } || code.ReadByte() != 0x28 || Name(code.ReadInt32()) != "get_HasValue" || code.ReadByte() != 0x2D) throw new NotPlain();
            code.ReadSByte();
            var other = code.ReadByte() switch
            {
                0x7E => Static(method, reader, code.ReadInt32()).Text,
                0x28 when Method(method, reader, code.ReadInt32()) is { IsStatic: true, IsSpecialName: true, IsPublic: true } getter && getter.Name.StartsWith("get_", StringComparison.Ordinal) && Usable(getter.DeclaringType!) => $"{format(getter.DeclaringType!)}.{escape(getter.Name[4..])}",
                _ => throw new NotPlain(),
            };
            if (code.ReadByte() != 0x2B) throw new NotPlain();
            code.ReadSByte();
            if (code.ReadByte() != load || code.ReadByte() != place || code.ReadByte() != 0x28 || Name(code.ReadInt32()) != "GetValueOrDefault") throw new NotPlain();
            return new($"({given.Text} ?? {other})", given.Type.GetGenericArguments()[0]);
        }

        string Name(int token) => MetadataTokens.EntityHandle(token) is { Kind: HandleKind.MemberReference } handle ? reader.GetString(reader.GetMemberReference((MemberReferenceHandle)handle).Name) : "";

        // The array with its last item is written where it is used.
        void Filled(Stack<Value> held, Value array)
        {
            if (!held.TryPop(out var kept) || !ReferenceEquals(kept.Items, array.Items)) throw new NotPlain();
            held.Push(new($"new {format(array.Type!.GetElementType()!)}[] {{ {string.Join(", ", array.Items!)} }}", array.Type));
        }

        Value Argument(int at)
        {
            if (!method.IsStatic && at-- == 0) return method.DeclaringType!.IsValueType && !method.IsConstructor ? throw new NotPlain() : new("this", method.DeclaringType, true);
            return parameters[at].ParameterType is { IsByRef: true } by ? new($"{(parameters[at].IsOut ? "out" : parameters[at].IsIn ? "in" : "ref")} {escape(parameters[at].Name!)}", by.GetElementType()) { IsReference = true }
                : new(escape(parameters[at].Name!), parameters[at].ParameterType);
        }
    }

    private static Value Number(int value) => new(value.ToString(CultureInfo.InvariantCulture), null, Constant: value);
    /// <summary>Before the other constructor there are no steps: an object that is made and set for it is made with what it has.</summary>
    private static string Inline(List<string> steps, string given)
    {
        if (steps.Count == 0) return given;
        var made = steps[0].Split(" = ", 2);
        var name = made[0].StartsWith("var ", StringComparison.Ordinal) ? made[0][4..] : throw new NotPlain();
        if (steps.Skip(1).Any(step => !step.StartsWith(name + ".", StringComparison.Ordinal) || step.IndexOf(" = ", StringComparison.Ordinal) < 0) || given != name) throw new NotPlain();
        given = $"{made[1]} {{ {string.Join(", ", steps.Skip(1).Select(step => step[(name.Length + 1)..]))} }}";
        steps.Clear();
        return given;
    }

    private static string Atom(Value value) => value.IsReference ? throw new NotPlain() : value.IsAtom ? value.Text : $"({value.Text})";

    /// <summary>A value where a type is expected: the numbers of the machine are truths and members of enumerations too.</summary>
    private string As(Value value, Type type)
    {
        if (value.IsReference || value.Text.Length == 0) throw new NotPlain();
        if (value.Constant is not int number)
            return value.Type is { } has && has != type && (has.IsPrimitive || has.IsEnum) && (type.IsPrimitive || type.IsEnum) ? has.FullName == "System.Boolean" || type.FullName == "System.Boolean" ? throw new NotPlain() : $"({format(type)}){Atom(value)}" : value.Text;
        if (type.FullName == "System.Boolean") return number != 0 ? "true" : "false";
        if (type.IsEnum) return $"({format(type)}){(number < 0 ? $"({number})" : value.Text)}";
        return type.FullName switch { "System.Char" => $"(char){number}", "System.Object" => throw new NotPlain(), _ => value.Text };
    }

    private string Arguments(MethodBase called, Stack<Value> stack)
    {
        var given = new List<string>();
        foreach (var p in called.GetParameters().Reverse())
        {
            var one = stack.Pop();
            if (p.ParameterType.IsByRef != one.IsReference || one.IsReference && p.ParameterType.GetElementType() != one.Type) throw new NotPlain();
            if (one.IsReference) { given.Add(one.Text); continue; }
            given.Add(one.Items != null ? throw new NotPlain() : As(one, p.ParameterType));
        }
        given.Reverse();
        return string.Join(", ", given);
    }

    private static bool Usable(Type t) => t.IsVisible && (!t.IsGenericType || t.GetGenericArguments().All(Usable));

    private void Call(MethodBase from, MethodBase called, bool direct, Stack<Value> stack, List<string> steps)
    {
        var owner = called.DeclaringType!;
        if (!Usable(owner) || called.IsGenericMethod) throw new NotPlain();
        if (called.IsStatic && Operators.TryGetValue(called.Name, out var sign) && called.GetParameters() is { Length: 2 } sides)
        {
            var (b, a) = (stack.Pop(), stack.Pop());
            stack.Push(new($"{Atom(a with { Text = As(a, sides[0].ParameterType) })} {sign} {Atom(b with { Text = As(b, sides[1].ParameterType) })}", ((MethodInfo)called).ReturnType, IsAtom: false));
            return;
        }
        var given = Arguments(called, stack);
        if (called is ConstructorInfo)
        {
            // What the constructor of the base class takes is written by the one who writes the constructor.
            if (from is not ConstructorInfo || !stack.Pop().IsThis || owner != from.DeclaringType!.BaseType && owner != from.DeclaringType || _chained != null) throw new NotPlain();
            if (!(called.IsPublic || called.IsFamily || called.IsFamilyOrAssembly)) throw new NotPlain();
            given = Inline(steps, given);
            _chained = owner.FullName == "System.Object" ? "" : $" : {(owner == from.DeclaringType ? "this" : "base")}({given})";
            return;
        }
        bool mine = owner.IsAssignableFrom(from.DeclaringType);
        if (!(called.IsPublic || mine && (called.IsFamily || called.IsFamilyOrAssembly))) throw new NotPlain();
        var target = called.IsStatic ? format(owner) : null;
        if (target == null)
        {
            var self = stack.Pop();
            if (owner.IsValueType && !self.IsPlace) throw new NotPlain();
            // A member called directly is the one of the base class, which the class may have hidden.
            target = self.IsThis ? direct && owner != from.DeclaringType ? "base" : "this" : Atom(self);
        }
        string text;
        if (called.IsSpecialName)
        {
            if (called.Name.StartsWith("op_Implicit", StringComparison.Ordinal)) { stack.Push(new($"({format(((MethodInfo)called).ReturnType)})({given})", ((MethodInfo)called).ReturnType, IsAtom: false)); return; }
            if (called.Name.StartsWith("get_", StringComparison.Ordinal) && called.GetParameters().Length == 0) text = $"{target}.{escape(called.Name[4..])}";
            else if (called.Name.StartsWith("set_", StringComparison.Ordinal) && called.GetParameters().Length == 1) text = $"{target}.{escape(called.Name[4..])} = {given}";
            else throw new NotPlain();
        }
        else text = $"{target}.{escape(called.Name)}({given})";
        if (called is MethodInfo { ReturnType.FullName: "System.Void" }) steps.Add(text);
        else stack.Push(new(text, ((MethodInfo)called).ReturnType));
    }

    /// <summary>The property a field holds the value of, when it is one that only holds it.</summary>
    private static PropertyInfo? Held(Type owner, string field)
        => field.StartsWith('<') && field.IndexOf('>') is > 0 and var end ? owner.GetProperty(field[1..end], BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance | BindingFlags.Static | BindingFlags.DeclaredOnly) : null;

    /// <summary>Whether a property only gives and takes the value of a field, which no other one does.</summary>
    public bool IsKept(PropertyInfo property) => FieldOf(property) is not 0 and var field && property.DeclaringType!.GetProperties(Declared).Count(other => FieldOf(other) == field) == 1;

    private const BindingFlags Declared = BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance | BindingFlags.Static | BindingFlags.DeclaredOnly;

    private int FieldOf(PropertyInfo property)
    {
        if (property.GetMethod is not { IsAbstract: false } getter || property.GetIndexParameters().Length > 0 || property.PropertyType.IsByRef) return 0;
        // ldfld of `this`, or ldsfld: the number of the field is the same in both accessors.
        var (gets, isStatic) = (Bytes(getter), getter.IsStatic);
        if (!(isStatic ? gets is [0x7E, _, _, _, 0x04, 0x2A] : gets is [0x02, 0x7B, _, _, _, 0x04, 0x2A])) return 0;
        int field = BitConverter.ToInt32(gets, isStatic ? 1 : 2);
        if (property.SetMethod is not { } setter) return field;
        var sets = Bytes(setter);
        return (isStatic ? sets is [0x02, 0x80, _, _, _, 0x04, 0x2A] : sets is [0x02, 0x03, 0x7D, _, _, _, 0x04, 0x2A]) && BitConverter.ToInt32(sets, isStatic ? 2 : 3) == field ? field : 0;
    }

    private byte[] Bytes(MethodInfo method)
    {
        var (image, reader) = Open(method.DeclaringType!.Assembly);
        var at = reader.GetMethodDefinition((MethodDefinitionHandle)MetadataTokens.EntityHandle(method.MetadataToken)).RelativeVirtualAddress;
        return at == 0 ? [] : image.GetMethodBody(at).GetILBytes() ?? [];
    }

    /// <summary>The property that has the value of a field: the compiler wrote the field for it, or it does nothing else.</summary>
    private PropertyInfo? Held(Type owner, string field, int token)
        => Held(owner, field) ?? (keeps(owner) ? owner.GetProperties(Declared).FirstOrDefault(p => FieldOf(p) == token && IsKept(p)) : null);

    private void Store(MethodBase from, MetadataReader reader, int token, Stack<Value> stack, List<string> steps)
    {
        var (value, self) = (stack.Pop(), stack.Pop());
        if (!self.IsThis || from is not ConstructorInfo || MetadataTokens.EntityHandle(token) is not { Kind: HandleKind.FieldDefinition } handle) throw new NotPlain();
        if (Held(from.DeclaringType!, reader.GetString(reader.GetFieldDefinition((FieldDefinitionHandle)handle).Name), token) is not { GetMethod: { } get } held || !(get.IsPublic || get.IsFamily || get.IsFamilyOrAssembly)) throw new NotPlain();
        steps.Add($"this.{escape(held.Name)} = {As(value, held.PropertyType)}");
    }

    private Value Load(MethodBase from, MetadataReader reader, int token, Value self)
    {
        if (MetadataTokens.EntityHandle(token) is not { Kind: HandleKind.FieldDefinition } handle) throw new NotPlain();
        if (!self.IsThis || Held(from.DeclaringType!, reader.GetString(reader.GetFieldDefinition((FieldDefinitionHandle)handle).Name), token) is not { } held || from.Name == "get_" + held.Name || held.GetMethod?.IsPublic != true) throw new NotPlain();
        return new($"this.{escape(held.Name)}", held.PropertyType);
    }

    private Value Static(MethodBase from, MetadataReader reader, int token)
    {
        var handle = MetadataTokens.EntityHandle(token);
        var (owner, name) = handle.Kind switch
        {
            HandleKind.FieldDefinition => (OwnerOf(from, reader, reader.GetFieldDefinition((FieldDefinitionHandle)handle).GetDeclaringType()), reader.GetString(reader.GetFieldDefinition((FieldDefinitionHandle)handle).Name)),
            HandleKind.MemberReference => (OwnerOf(from, reader, reader.GetMemberReference((MemberReferenceHandle)handle).Parent), reader.GetString(reader.GetMemberReference((MemberReferenceHandle)handle).Name)),
            _ => throw new NotPlain(),
        };
        if (owner.GetField(name, BindingFlags.Public | BindingFlags.Static) is not { } field || !Usable(owner)) throw new NotPlain();
        return new($"{format(owner)}.{escape(name)}", field.FieldType);
    }

    // ---- Tokens ------------------------------------------------------------------------------------------------------------

    /// <summary>A type of another assembly.</summary>
    public Type? Find(Type from, string assembly, string name) => from.Module.Assembly.GetReferencedAssemblies().Any(a => a.Name == assembly) ? Names.Loaded?.LoadFromAssemblyName(assembly).GetType(name) : null;

    private static Type OwnerOf(MethodBase from, MetadataReader reader, EntityHandle handle) => new Names(from.Module.Assembly).Find(reader, handle) ?? throw new NotPlain();
    private static Type TypeOf(MethodBase from, MetadataReader reader, int token) => OwnerOf(from, reader, MetadataTokens.EntityHandle(token)) is { } t && Usable(t) ? t : throw new NotPlain();

    private static MethodBase Method(MethodBase from, MetadataReader reader, int token)
    {
        const BindingFlags All = BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance | BindingFlags.Static | BindingFlags.DeclaredOnly;
        var handle = MetadataTokens.EntityHandle(token);
        if (handle.Kind == HandleKind.MethodDefinition)
        {
            var owner = OwnerOf(from, reader, reader.GetMethodDefinition((MethodDefinitionHandle)handle).GetDeclaringType());
            return owner.GetMethods(All).Cast<MethodBase>().Concat(owner.GetConstructors(All)).FirstOrDefault(m => m.MetadataToken == token) ?? throw new NotPlain();
        }
        if (handle.Kind != HandleKind.MemberReference) throw new NotPlain();
        var reference = reader.GetMemberReference((MemberReferenceHandle)handle);
        var type = OwnerOf(from, reader, reference.Parent);
        if (type.IsGenericType) throw new NotPlain();
        var name = reader.GetString(reference.Name);
        var wanted = reference.DecodeMethodSignature(new Names(from.Module.Assembly), null).ParameterTypes;
        return type.GetMethods(All).Cast<MethodBase>().Concat(type.GetConstructors(All)).FirstOrDefault(m => m.Name == name && m.GetParameters().Select(static p => p.ParameterType).SequenceEqual(wanted)) ?? throw new NotPlain();
    }

    /// <summary>Finds the types of signatures by their names; a generic one has no answer.</summary>
    private sealed class Names(Assembly assembly) : ISignatureTypeProvider<Type, object?>
    {
        public Type? Find(MetadataReader reader, EntityHandle handle) => handle.Kind switch
        {
            HandleKind.TypeDefinition => GetTypeFromDefinition(reader, (TypeDefinitionHandle)handle, 0),
            HandleKind.TypeReference => GetTypeFromReference(reader, (TypeReferenceHandle)handle, 0),
            _ => null,
        };

        public Type GetTypeFromDefinition(MetadataReader reader, TypeDefinitionHandle handle, byte kind)
        {
            var definition = reader.GetTypeDefinition(handle);
            var name = reader.GetString(definition.Name);
            if (!definition.GetDeclaringType().IsNil) return GetTypeFromDefinition(reader, definition.GetDeclaringType(), 0).GetNestedType(name, BindingFlags.Public | BindingFlags.NonPublic) ?? throw new NotPlain();
            return assembly.GetType($"{reader.GetString(definition.Namespace)}.{name}") ?? throw new NotPlain();
        }

        public Type GetTypeFromReference(MetadataReader reader, TypeReferenceHandle handle, byte kind)
        {
            var reference = reader.GetTypeReference(handle);
            var name = reader.GetString(reference.Name);
            if (reference.ResolutionScope.Kind == HandleKind.TypeReference) return GetTypeFromReference(reader, (TypeReferenceHandle)reference.ResolutionScope, 0).GetNestedType(name) ?? throw new NotPlain();
            if (reference.ResolutionScope.Kind != HandleKind.AssemblyReference) throw new NotPlain();
            var wanted = reader.GetString(reader.GetAssemblyReference((AssemblyReferenceHandle)reference.ResolutionScope).Name);
            return Context().LoadFromAssemblyName(wanted).GetType($"{reader.GetString(reference.Namespace)}.{name}") ?? throw new NotPlain();
        }

        private MetadataLoadContext Context() => Loaded ?? throw new NotPlain();
        public static MetadataLoadContext? Loaded { get; set; }

        private Type Core(string name) => Context().CoreAssembly!.GetType("System." + name)!;
        public Type GetPrimitiveType(PrimitiveTypeCode code) => Core(code.ToString());
        public Type GetSZArrayType(Type element) => element.MakeArrayType();
        public Type GetByReferenceType(Type element) => element.MakeByRefType();
        public Type GetPointerType(Type element) => element.MakePointerType();
        public Type GetArrayType(Type element, ArrayShape shape) => throw new NotPlain();
        public Type GetPinnedType(Type element) => throw new NotPlain();
        public Type GetModifiedType(Type modifier, Type unmodified, bool isRequired) => unmodified;
        public Type GetFunctionPointerType(MethodSignature<Type> signature) => throw new NotPlain();
        public Type GetGenericInstantiation(Type definition, ImmutableArray<Type> arguments) => definition.MakeGenericType([.. arguments]);
        public Type GetGenericMethodParameter(object? context, int index) => throw new NotPlain();
        public Type GetGenericTypeParameter(object? context, int index) => throw new NotPlain();
        public Type GetTypeFromSpecification(MetadataReader reader, object? context, TypeSpecificationHandle handle, byte kind) => throw new NotPlain();
    }

    public static MetadataLoadContext? Context { set => Names.Loaded = value; }
}
