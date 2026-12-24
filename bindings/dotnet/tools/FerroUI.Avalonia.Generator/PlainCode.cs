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
/// another member, a cast, that they are not for use. Their code is a line without a branch over members that applications could call too, so it is a fact
/// of the API as the default of a property is. A member that uses what only its class sees is one where it is a declaration: it keeps a value, gives one or
/// passes a call on. Anything else has no answer here.</summary>
internal sealed class PlainCode(Func<Type, string> format, Func<string, string> escape, Func<object?, Type, string> literal, Func<Type, bool> keeps, Func<MethodBase, bool> isWritten, Func<Type, bool> isPresent, Func<MemberInfo, bool> isThere, Func<FieldInfo, bool> isNamed, Action<MethodBase> names)
{
    private readonly Dictionary<string, (PEReader Image, MetadataReader Reader)> _images = new(StringComparer.Ordinal);

    private (PEReader Image, MetadataReader Reader) Open(Assembly assembly)
    {
        if (_images.TryGetValue(assembly.Location, out var known)) return known;
        var image = new PEReader(File.OpenRead(assembly.Location));
        return _images[assembly.Location] = (image, image.GetMetadataReader());
    }

    /// <summary>The annotations of the constraints of a type parameter, in their order: reflection has none of a constraint. No value where it has the one that holds around it.</summary>
    internal byte?[] AnnotationsOfConstraints(Type parameter)
    {
        var reader = Open(parameter.Module.Assembly).Reader;
        var of = reader.GetGenericParameter((GenericParameterHandle)MetadataTokens.EntityHandle(parameter.MetadataToken));
        return of.GetConstraints().Select(one => reader.GetGenericParameterConstraint(one).GetCustomAttributes().Select(reader.GetCustomAttribute).Where(a => NameOf(a.Constructor) == "NullableAttribute")
            .Select(a => reader.GetBlobBytes(a.Value) is var value && value.Length > 5 ? (byte?)value[6] : value[2]).FirstOrDefault()).ToArray();

        // The value begins after two bytes: one annotation, or the number of them and each. The attribute is in the assembly itself.
        string? NameOf(EntityHandle constructor) => constructor.Kind == HandleKind.MethodDefinition
            ? reader.GetString(reader.GetTypeDefinition(reader.GetMethodDefinition((MethodDefinitionHandle)constructor).GetDeclaringType()).Name)
            : reader.GetMemberReference((MemberReferenceHandle)constructor).Parent is { Kind: HandleKind.TypeReference } parent ? reader.GetString(reader.GetTypeReference((TypeReferenceHandle)parent).Name) : null;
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

        /// <summary>Whether nothing is refused in its place, with an exception.</summary>
        public bool IsRefused { get; init; }

        /// <summary>Whether it is the same each time it is written: an argument, a variable, a constant.</summary>
        public bool IsFixed { get => field || IsThis || IsReference || Constant != null; init; }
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
            // One that answers an interface is seen through that.
            _isInside = method is { IsPrivate: true, IsVirtual: false };
            _checks.Clear();
            var steps = _steps = Read(method, out var result);
            if (_isInside && steps.Count(step => !IsSaid(method, step)) + (result is null or { IsThis: true } ? 0 : 1) > 1) return null;
            if (method is MethodInfo { ReturnType.FullName: not "System.Void" } returning)
                return steps.Count == 0 ? $"=> {As(result!, returning.ReturnType)};" : $"{{ {string.Concat(steps.Select(static s => s + "; "))}return {As(result!, returning.ReturnType)}; }}";
            return result != null ? $"=> {result.Text};" : "{ " + string.Concat(steps.Select(static s => s + "; ")) + "}";
        }
        catch (Exception e) when (e is NotPlain or BadImageFormatException or NotSupportedException or FileNotFoundException or TypeLoadException or IndexOutOfRangeException or InvalidOperationException) { return null; }
    }

    /// <summary>Whether only its class sees the method that is read, or a field it uses, but for a constructor that gives one its value.</summary>
    private bool _isInside;

    /// <summary>The steps that look at the arguments before anything is done: with a method of the class that gives nothing back.</summary>
    private readonly HashSet<string> _checks = new(StringComparer.Ordinal);

    /// <summary>Whether a step is part of a declaration: an argument that is refused or looked at, one that is kept, and in a constructor any value that is kept.</summary>
    private bool IsSaid(MethodBase method, string step)
        => step == "this.VerifyAccess()" || step.StartsWith("global::System.ArgumentNullException.ThrowIfNull(", StringComparison.Ordinal) || step.StartsWith("global::System.ArgumentException.ThrowIfNullOrEmpty(", StringComparison.Ordinal) || _checks.Contains(step)
            || step.StartsWith("this.", StringComparison.Ordinal) && step.Split(" = ") is [_, var kept] && (method is ConstructorInfo || method.GetParameters().Any(one => escape(one.Name!) == kept));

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
    /// <summary>How many steps a constructor has before the other one it begins with: the values its class begins with.</summary>
    private int _begins;
    private List<string> _steps = [];

    /// <summary>The call of the other constructor a constructor begins with, and its body. What it sets are properties.</summary>
    /// <param name="isSaid">Whether a field or a property the class has a value for from the beginning says that value where it is, so that it is no step here.</param>
    public (string Chained, string Body)? Constructor(ConstructorInfo c, Func<string, bool>? isSaid = null)
    {
        var body = Body(c);
        return body == null ? null : (_chained ?? "", isSaid is null || _begins == 0 ? body : "{ " + string.Concat(_steps.Where((step, i) => i >= _begins || !IsBegun(step)).Select(static s => s + "; ")) + "}");

        bool IsBegun(string step) => step.StartsWith("this.", StringComparison.Ordinal) && step.IndexOf(" = ", StringComparison.Ordinal) is > 0 and var end && isSaid(step[5..end].TrimStart('@'));
    }

    /// <summary>What a method does, and what it returns.</summary>
    private List<string> Read(MethodBase method, out Value? result)
    {
        // A local is written where it is used, but for one whose value would be made twice, or later than it was: that is found on the way.
        var variables = new HashSet<int>();
        while (true) if (Read(method, variables, out result) is { } steps) return steps;
    }

    /// <summary>What a method does with these of its locals as variables, or null when another one has to be, which is among them then.</summary>
    private List<string>? Read(MethodBase method, HashSet<int> variables, out Value? result)
    {
        (_chained, _begins) = (null, 0);
        if (method.IsAbstract || method.IsStatic && method.DeclaringType is { IsValueType: true, IsGenericType: false } && method.Name is not ("op_Implicit" or "op_Explicit")) throw new NotPlain();
        var (image, reader) = Open(method.DeclaringType!.Assembly);
        var definition = reader.GetMethodDefinition((MethodDefinitionHandle)MetadataTokens.EntityHandle(method.MetadataToken));
        if (definition.RelativeVirtualAddress == 0) throw new NotPlain();
        var body = image.GetMethodBody(definition.RelativeVirtualAddress);
        if (body.ExceptionRegions.Length > 0) throw new NotPlain();
        var code = body.GetILReader();
        // Each with how many steps and values were before it, and whether it was used.
        var locals = new Dictionary<int, (Value Value, int Steps, int Depth, bool IsUsed)>();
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
                case >= 0x0A and <= 0x0D:
                    var aside = stack.Pop();
                    if (variables.Contains(op - 0x0A) && !aside.IsFixed) Settle();
                    locals[op - 0x0A] = (variables.Contains(op - 0x0A) && !aside.IsFixed ? Variable(aside) : aside, steps.Count, stack.Count, false);
                    break;
                case >= 0x06 and <= 0x09:
                    if (Local(op - 0x06) is not { } kept) return null;
                    stack.Push(kept);
                    break;
                case 0x12 or 0x0F:
                    int place = code.ReadByte();
                    // The default of a type: a local nothing was put in.
                    if (op == 0x12 && Follows(0xFE, 0x15)) { locals[place] = (new($"default({format(TypeOf(method, reader, code.ReadInt32()))})", null) { IsFixed = true }, 0, 0, false); break; }
                    // A member of an argument that is a value.
                    if (op == 0x0F && Argument(place) is { Type.Name: not "Nullable`1" } argument) { stack.Push(argument with { IsPlace = true }); break; }
                    if ((op == 0x0F ? Argument(place) : Local(place)) is not { } given) return null;
                    // A value put aside is where it lies: a member is called on it.
                    stack.Push(given.Type is { IsValueType: true, Name: not "Nullable`1" } ? given with { IsPlace = true } : Defaulted(given, op, place));
                    break;
                case 0x14: stack.Push(new("null", null) { IsFixed = true }); break;
                case >= 0x15 and <= 0x1E: stack.Push(Number(op - 0x16)); break;
                case 0x1F: stack.Push(Number(code.ReadSByte())); break;
                case 0x20: stack.Push(Number(code.ReadInt32())); break;
                case 0x23: stack.Push(new(literal(code.ReadDouble(), typeof(double)), null) { IsFixed = true }); break;
                case 0x72: stack.Push(new(literal(reader.GetUserString((UserStringHandle)MetadataTokens.Handle(code.ReadInt32())), typeof(string)), null) { IsFixed = true }); break;
                case 0x26: var unused = stack.Pop(); Settle(); steps.Add(unused.IsRefused ? $"global::System.ArgumentNullException.ThrowIfNull({unused.Text.Split(" ?? ", 2)[0]})" : unused.Text.Contains(" ?? throw ", StringComparison.Ordinal) ? "_ = " + unused.Text : unused.Text); break;
                case 0x2A:
                    if (code.RemainingBytes > 0 || stack.Count > 1) throw new NotPlain();
                    if (stack.Count == 1) result = stack.Pop();
                    if (result?.Text.Length == 0) throw new NotPlain();
                    return steps;
                // A member that only refuses.
                case 0x7A:
                    if (code.RemainingBytes > 0 || stack.Count != 1 || steps.Count > 0 || method is ConstructorInfo || !stack.Peek().Text.StartsWith("new ", StringComparison.Ordinal)) throw new NotPlain();
                    result = new($"throw {stack.Pop().Text}", null);
                    return steps;
                case 0x28 or 0x6F: Call(method, Method(method, reader, code.ReadInt32()), op == 0x28, stack, steps, Settle); break;
                case 0x73:
                    var made = Method(method, reader, code.ReadInt32());
                    if (made is not ConstructorInfo || !Usable(made.DeclaringType!) || !IsKnown(made)) throw new NotPlain();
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
                case 0xA5: // unbox.any: a cast
                    var typed = TypeOf(method, reader, code.ReadInt32());
                    stack.Push(new($"({format(typed)}){Atom(stack.Pop())}", typed, IsAtom: false));
                    break;
                case 0xD0: // ldtoken and what makes a type of it
                    var named = TypeOf(method, reader, code.ReadInt32());
                    if (!Follows(0x28) || Method(method, reader, code.ReadInt32()) is not { Name: "GetTypeFromHandle" } typeOf) throw new NotPlain();
                    stack.Push(new($"typeof({format(named)})", typeOf.DeclaringType) { IsFixed = true });
                    break;
                case 0x10: // An argument that is refused where it is nothing, and has its place again.
                    if (stack.Pop() is not { IsRefused: true } refused || Argument(code.ReadByte()) is not { IsReference: false } again || !refused.Text.StartsWith($"{again.Text} ?? ", StringComparison.Ordinal)) throw new NotPlain();
                    Settle();
                    steps.Add($"global::System.ArgumentNullException.ThrowIfNull({again.Text})");
                    break;
                // Where a value of the object lies: a member is called on it.
                case 0x7C:
                    var (within, lies) = FieldOf(method, reader, code.ReadInt32());
                    if (!stack.Pop().IsThis || within != method.DeclaringType || !isThere(lies) || lies.Name.StartsWith('<')) throw new NotPlain();
                    _isInside = true;
                    stack.Push(new($"this.{escape(lies.Name)}", lies.FieldType) { IsPlace = true });
                    break;
                // if (given == null) throw new ArgumentNullException("given");
                case 0x2D:
                    if (stack.Pop() is not { IsFixed: true, IsReference: false, IsThis: false } tested || stack.Count > 0 || Refusal(tested) is not { IsRefused: true } no || !no.Text.EndsWith($"({literal(tested.Text, typeof(string))})", StringComparison.Ordinal)) throw new NotPlain();
                    steps.Add($"global::System.ArgumentNullException.ThrowIfNull({tested.Text})");
                    break;
                // A method that is given on: `new EventHandler(this.OnChanged)`.
                case 0xFE06:
                    var handler = Method(method, reader, code.ReadInt32());
                    if (handler.IsGenericMethod || handler.Name.AsSpan().IndexOfAny('<', '.') >= 0 || !(IsKnown(handler) || isThere(handler)) || !Follows(0x73) || Method(method, reader, code.ReadInt32()) is not ConstructorInfo { DeclaringType: { } calls } || !Usable(calls)) throw new NotPlain();
                    var heard = stack.Pop();
                    _isInside |= !handler.IsPublic;
                    stack.Push(new($"new {format(calls)}({(handler.IsStatic ? format(handler.DeclaringType!) : Atom(heard))}.{escape(handler.Name)})", calls));
                    break;
                case 0x7E: stack.Push(Static(method, reader, code.ReadInt32())); break;
                case 0x7D: Store(method, reader, code.ReadInt32(), stack, steps, Settle); break;
                case 0x7B: stack.Push(Load(method, reader, code.ReadInt32(), stack.Pop())); break;
                case 0x6A when stack.Peek().Constant != null: break; // conv.i8: a constant is written the same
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
                // A truth that is compared with the other one.
                case 0xFE01 when stack.Peek() is { Text: "null", Constant: null }: IsNull("is null"); break;
                case 0xFE03 when stack.Peek() is { Text: "null", Constant: null }: IsNull("is not null"); break;
                case 0xFE01:
                    if (stack.Pop().Constant is not 0 || stack.Pop() is not { Type.FullName: "System.Boolean" } truth) throw new NotPlain();
                    stack.Push(new($"!{Atom(truth)}", truth.Type, IsAtom: false));
                    break;
                case 0x65: var positive = stack.Pop(); stack.Push(new($"-{Atom(positive)}", positive.Type, IsAtom: false)); break;
                // An array and what is in it.
                case 0x8D:
                    var item = TypeOf(method, reader, code.ReadInt32());
                    if (stack.Pop().Constant is not int length) throw new NotPlain();
                    // One that nothing is put in has the defaults: the compiler leaves out what is zero.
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
                    if (Refused(twice) is { } sure) { stack.Push(sure); break; }
                    // Something is put in it: it has no text before all of it is.
                    if (twice.Items != null) twice = twice with { Text = "" };
                    else if (twice.Text.StartsWith("new ", StringComparison.Ordinal) || !twice.IsFixed && !twice.Text.Contains('('))
                    {
                        Settle();
                        twice = Variable(twice);
                    }
                    else if (!twice.IsFixed) throw new NotPlain();
                    stack.Push(twice); stack.Push(twice);
                    break;
                default: throw new NotPlain();
            }
        }
        throw new NotPlain();

        // A value that is compared with nothing.
        void IsNull(string says)
        {
            stack.Pop();
            stack.Push(new($"{Atom(stack.Pop())} {says}", Names.Loaded!.CoreAssembly!.GetType("System.Boolean"), IsAtom: false));
        }

        // Something is done: what waits on the stack was made before it, so that it is a variable from here on. What a constructor gives the other one it begins with is written in its place (`Inline`).
        void Settle()
        {
            if (method is ConstructorInfo && _chained == null || stack.All(static one => one.IsFixed || one.Items != null)) return;
            var waiting = stack.Reverse().ToArray();
            stack.Clear();
            foreach (var one in waiting) stack.Push(one.IsFixed || one.Items != null ? one : Variable(one));
        }

        // Has a value made once, here.
        Value Variable(Value value)
        {
            if (value.Text.Length == 0) throw new NotPlain();
            steps.Add($"var made{steps.Count} = {value.Text}");
            return value with { Text = $"made{steps.Count - 1}", IsAtom = true, IsFixed = true, IsRefused = false, Items = null };
        }

        // The value of a local, or nothing when it has to be a variable: it is used again, or something else was done or asked for since it was made.
        Value? Local(int place)
        {
            if (!locals.TryGetValue(place, out var local)) throw new NotPlain();
            if (!local.Value.IsFixed && (local.IsUsed || steps.Count != local.Steps || stack.Take(stack.Count - local.Depth).Any(static since => !since.IsFixed)))
                return variables.Add(place) ? null : throw new NotPlain();
            locals[place] = local with { IsUsed = true };
            return local.Value;
        }

        // Whether these bytes are next, which are read then.
        bool Follows(params ReadOnlySpan<byte> bytes)
        {
            int at = code.Offset;
            foreach (var one in bytes)
                if (code.RemainingBytes == 0 || code.ReadByte() != one) { code.Offset = at; return false; }
            return true;
        }

        // brtrue L; pop; ldstr text; newobj an exception that says it; throw; L: which refuses nothing.
        Value? Refused(Value given)
        {
            return given.IsAtom && !given.IsReference && given.Items == null && Follows(0x2D) ? Refusal(given, 0x26) : null;
        }

        // The rest of it, after the branch.
        Value Refusal(Value given, params ReadOnlySpan<byte> first)
        {
            int over = code.ReadSByte(), from = code.Offset;
            if (!Follows([.. first, 0x72])) throw new NotPlain();
            var name = reader.GetUserString((UserStringHandle)MetadataTokens.Handle(code.ReadInt32()));
            if (!Follows(0x73) || Method(method, reader, code.ReadInt32()) is not ConstructorInfo { DeclaringType: { IsPublic: true } refusal } made || made.GetParameters() is not [{ ParameterType.FullName: "System.String" }] || !Follows(0x7A) || code.Offset != from + over) throw new NotPlain();
            return new($"{given.Text} ?? throw new {format(refusal)}({literal(name, typeof(string))})", given.Type, IsAtom: false) { IsRefused = refusal.FullName == "System.ArgumentNullException" };
        }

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
            if (!method.IsStatic && at-- == 0) return method.DeclaringType is { IsValueType: true, IsGenericType: false } && !method.IsConstructor ? throw new NotPlain() : new("this", method.DeclaringType, true) { IsPlace = method.DeclaringType!.IsValueType };
            return parameters[at].ParameterType is { IsByRef: true } by ? new($"{(parameters[at].IsOut ? "out" : parameters[at].IsIn ? "in" : "ref")} {escape(parameters[at].Name!)}", by.GetElementType()) { IsReference = true }
                : new(escape(parameters[at].Name!), parameters[at].ParameterType) { IsFixed = true };
        }
    }

    private static Value Number(int value) => new(value.ToString(CultureInfo.InvariantCulture), null, Constant: value);
    /// <summary>What is before the other constructor: the values the class begins with, which stay steps of the body, and an object that is made and set for that constructor, which is made with what it has.</summary>
    private static string Inline(List<string> steps, string given)
    {
        int first = steps.FindLastIndex(static step => step.StartsWith("this.", StringComparison.Ordinal)) + 1;
        if (steps.Count == first) return given;
        var made = steps[first].Split(" = ", 2);
        var name = made[0].StartsWith("var ", StringComparison.Ordinal) ? made[0][4..] : throw new NotPlain();
        var set = steps.Skip(first + 1).ToArray();
        if (set.Any(step => !step.StartsWith(name + ".", StringComparison.Ordinal) || step.IndexOf(" = ", StringComparison.Ordinal) < 0) || given != name) throw new NotPlain();
        steps.RemoveRange(first, steps.Count - first);
        return $"{made[1]} {{ {string.Join(", ", set.Select(step => step[(name.Length + 1)..]))} }}";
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
            given.Add(one.Items != null ? throw new NotPlain() : IsOfOther(called, p, one) ? $"({format(p.ParameterType)}){Atom(one)}" : As(one, p.ParameterType));
        }
        given.Reverse();
        return string.Join(", ", given);
    }

    /// <summary>Whether another member of the name takes the value as what it is: the compiler would call that one, where the code gives the value as less.</summary>
    private static bool IsOfOther(MethodBase called, ParameterInfo place, Value value)
        => value is { Constant: null, Type: { IsValueType: false } type } && !Same(type, place.ParameterType) && called is MethodInfo
            && called.DeclaringType!.GetMember(called.Name, MemberTypes.Method, BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Static | BindingFlags.Instance).Cast<MethodBase>()
                .Any(other => other != called && other.GetParameters() is var given && given.Length == called.GetParameters().Length && given[place.Position].ParameterType.IsAssignableFrom(type) && !Same(given[place.Position].ParameterType, place.ParameterType));

    private bool Usable(Type t) => t.IsGenericParameter || (t.HasElementType ? Usable(t.GetElementType()!) : (t.IsVisible || isPresent(t.IsGenericType ? t.GetGenericTypeDefinition() : t)) && (!t.IsGenericType || t.GetGenericArguments().All(Usable)));

    /// <summary>Whether applications see a member, or it is internal and somebody has written it.</summary>
    private bool IsKnown(MethodBase m) => m.IsPublic && IsSeen(m.DeclaringType!) || isThere(m);
    private static bool IsSeen(Type t) => (t.IsGenericType ? t.GetGenericTypeDefinition() : t).IsVisible;

    /// <summary>Whether two types are the same: one with its own type parameters is what the class calls itself.</summary>
    private static bool Same(Type a, Type b)
        => a == b || (a.IsGenericType && b.IsGenericType ? a.GetGenericTypeDefinition() == b.GetGenericTypeDefinition() && a.GetGenericArguments().Zip(b.GetGenericArguments()).All(static pair => Same(pair.First, pair.Second))
            : a.HasElementType && b.HasElementType && a.IsByRef == b.IsByRef && a.IsArray == b.IsArray && Same(a.GetElementType()!, b.GetElementType()!));

    private void Call(MethodBase from, MethodBase called, bool direct, Stack<Value> stack, List<string> steps, Action settle)
    {
        var owner = Same(called.DeclaringType!, from.DeclaringType!) ? from.DeclaringType! : called.DeclaringType!;
        // The checks of arguments .NET had not yet when they were written: their names are those of .NET here too.
        if (called.IsStatic && owner.FullName == "Avalonia.Utilities.ThrowHelper" && called.GetParameters().Length == 2 && called.Name is "ThrowIfNull" or "ThrowIfNullOrEmpty")
        {
            var refused = Arguments(called, stack).Split(", ");
            settle();
            steps.Add($"global::System.{(called.Name == "ThrowIfNull" ? "ArgumentNullException" : "ArgumentException")}.{called.Name}({(refused.Length == 2 && refused[1] == $"\"{refused[0]}\"" ? refused[0] : string.Join(", ", refused))})");
            return;
        }
        if (!Usable(owner) || called.IsGenericMethod && !called.GetGenericArguments().All(Usable)) throw new NotPlain();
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
            if (!(IsKnown(called) || called.IsFamily || called.IsFamilyOrAssembly || !called.IsPrivate && called.GetParameters().Length == 0 && owner.Assembly == from.DeclaringType!.Assembly)) throw new NotPlain();
            given = Inline(steps, given);
            _begins = steps.Count;
            _chained = owner.FullName == "System.Object" ? "" : $" : {(owner == from.DeclaringType ? "this" : "base")}({given})";
            return;
        }
        bool mine = owner.IsAssignableFrom(from.DeclaringType);
        if (!(IsKnown(called) || mine && (called.IsFamily || called.IsFamilyOrAssembly))) throw new NotPlain();
        names(called);
        var target = called.IsStatic ? format(owner) : null;
        if (target == null)
        {
            var self = stack.Pop();
            if (owner.IsValueType && !self.IsPlace) throw new NotPlain();
            // A member called directly is the one of the base class, which the class may have hidden.
            target = !(self.IsThis && direct) && IsHidden(self.IsThis ? from.DeclaringType : self.Type, called, owner) ? $"(({format(owner)}){Atom(self)})" : self.IsThis ? direct && owner != from.DeclaringType ? "base" : "this" : Atom(self);
        }
        string text;
        if (called.IsSpecialName)
        {
            if (called.Name.StartsWith("op_Implicit", StringComparison.Ordinal)) { stack.Push(new($"({format(((MethodInfo)called).ReturnType)})({given})", ((MethodInfo)called).ReturnType, IsAtom: false)); return; }
            if (called.Name.StartsWith("get_", StringComparison.Ordinal) && called.GetParameters().Length == 0) text = $"{target}.{escape(called.Name[4..])}";
            else if (called.Name.StartsWith("set_", StringComparison.Ordinal) && called.GetParameters().Length == 1) text = $"{target}.{escape(called.Name[4..])} = {given}";
            else if (called.Name.StartsWith("add_", StringComparison.Ordinal)) text = $"{target}.{escape(called.Name[4..])} += {given}";
            else if (called.Name.StartsWith("remove_", StringComparison.Ordinal)) text = $"{target}.{escape(called.Name[7..])} -= {given}";
            else throw new NotPlain();
        }
        else text = $"{target}.{escape(called.Name)}{(called.IsGenericMethod ? $"<{string.Join(", ", called.GetGenericArguments().Select(format))}>" : "")}({given})";
        if (called is MethodInfo { ReturnType.FullName: "System.Void" })
        {
            settle();
            if (called is { IsStatic: true, IsPrivate: true } && owner == from.DeclaringType && given.Split(", ").All(one => from.GetParameters().Any(own => escape(own.Name!) == one)) && steps.All(step => IsSaid(from, step))) _checks.Add(text);
            steps.Add(text);
        }
        else stack.Push(new(text, ((MethodInfo)called).ReturnType));
    }

    /// <summary>Whether a value has to be seen as another type for a member of that one: an interface may be answered where nobody sees it, and a class may have hidden what is above it.</summary>
    private static bool IsHidden(Type? seen, MethodBase called, Type owner)
    {
        if (seen is null || seen.IsGenericParameter || Same(seen, owner)) return false;
        if (owner.IsInterface) return !seen.IsInterface;
        for (var type = seen; type != null && !Same(type, owner); type = type.BaseType)
            if (type.GetMethods(Declared).Any(other => other.Name == called.Name && (other.Attributes & MethodAttributes.VtableLayoutMask) == MethodAttributes.NewSlot | !other.IsVirtual)) return true;
        return false;
    }

    /// <summary>The property a field holds the value of, when it is one that only holds it.</summary>
    private static PropertyInfo? Held(Type owner, string field)
        => field.StartsWith('<') && field.IndexOf('>') is > 0 and var end ? owner.GetProperty(field[1..end], BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance | BindingFlags.Static | BindingFlags.DeclaredOnly) : null;

    /// <summary>Whether a property only gives and takes the value of a field, which no other one does.</summary>
    public bool IsKept(PropertyInfo property) => FieldOf(property) is not 0 and var field && property.DeclaringType!.GetProperties(Declared).Count(other => FieldOf(other) == field) == 1;

    /// <summary>Whether a property gives the value of its field as it is: one written with `field` may do more.</summary>
    public bool IsRead(PropertyInfo property) => property.GetMethod is { IsAbstract: false } getter && Bytes(getter) is [0x02, 0x7B, _, _, _, _, 0x2A] or [0x7E, _, _, _, _, 0x2A];

    private const BindingFlags Declared = BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance | BindingFlags.Static | BindingFlags.DeclaredOnly;

    private int FieldOf(PropertyInfo property)
    {
        if (property.GetMethod is not { IsAbstract: false } getter || property.GetIndexParameters().Length > 0 || property.PropertyType.IsByRef) return 0;
        // ldfld of `this`, or ldsfld: the number of the field is the same in both accessors.
        var (gets, isStatic) = (Bytes(getter), getter.IsStatic);
        if (!(isStatic ? gets is [0x7E, _, _, _, 0x04 or 0x0A, 0x2A] : gets is [0x02, 0x7B, _, _, _, 0x04 or 0x0A, 0x2A])) return 0;
        int field = BitConverter.ToInt32(gets, isStatic ? 1 : 2);
        if (property.SetMethod is not { } setter) return field;
        var sets = Bytes(setter);
        return (isStatic ? sets is [0x02, 0x80, _, _, _, 0x04 or 0x0A, 0x2A] : sets is [0x02, 0x03, 0x7D, _, _, _, 0x04 or 0x0A, 0x2A]) && BitConverter.ToInt32(sets, isStatic ? 2 : 3) == field ? field : 0;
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

    /// <summary>The field a token names, with its type: one of a class with type parameters is a reference.</summary>
    private static (Type Owner, FieldInfo Field) FieldOf(MethodBase from, MetadataReader reader, int token)
    {
        var handle = MetadataTokens.EntityHandle(token);
        var (owner, name) = handle.Kind switch
        {
            HandleKind.FieldDefinition => (OwnerOf(from, reader, reader.GetFieldDefinition((FieldDefinitionHandle)handle).GetDeclaringType()), reader.GetFieldDefinition((FieldDefinitionHandle)handle).Name),
            HandleKind.MemberReference => (OwnerOf(from, reader, reader.GetMemberReference((MemberReferenceHandle)handle).Parent), reader.GetMemberReference((MemberReferenceHandle)handle).Name),
            _ => throw new NotPlain(),
        };
        if (Same(owner, from.DeclaringType!)) owner = from.DeclaringType!;
        return (owner, owner.GetField(reader.GetString(name), Declared) ?? throw new NotPlain());
    }

    private void Store(MethodBase from, MetadataReader reader, int token, Stack<Value> stack, List<string> steps, Action settle)
    {
        var (value, self) = (stack.Pop(), stack.Pop());
        var (owner, field) = FieldOf(from, reader, token);
        if (!self.IsThis || owner != from.DeclaringType || from is not ConstructorInfo && (!isThere(field) || field.Name.StartsWith('<'))) throw new NotPlain();
        _isInside |= from is not ConstructorInfo;
        var (name, type) = isThere(field) && !field.Name.StartsWith('<') ? (field.Name, field.FieldType) : Held(owner, field.Name, token) is { GetMethod: { } get } held && isWritten(get) ? (held.Name, held.PropertyType) : throw new NotPlain();
        settle();
        var target = $"this.{escape(name)}";
        // Handlers that are added or removed: `_changed += value`.
        foreach (var (does, sign) in new[] { ("Combine", "+="), ("Remove", "-=") })
            if (value.Text.StartsWith($"({format(type)})global::System.Delegate.{does}({target}, ", StringComparison.Ordinal) && value.Text.EndsWith(')'))
            {
                steps.Add($"{target} {sign} {value.Text[(value.Text.IndexOf(target, StringComparison.Ordinal) + target.Length + 2)..^1]}");
                return;
            }
        steps.Add($"{target} = {As(value, type)}");
    }

    private Value Load(MethodBase from, MetadataReader reader, int token, Value self)
    {
        var (owner, field) = FieldOf(from, reader, token);
        // A field everybody sees, as those of a tuple.
        if (!self.IsThis && field is { IsPublic: true, IsStatic: false } && IsSeen(owner) && Usable(owner)) return new($"{Atom(self)}.{escape(field.Name)}", field.FieldType);
        if (!self.IsThis || owner != from.DeclaringType) throw new NotPlain();
        if (isNamed(field)) return new($"this.{escape(field.Name)}", field.FieldType);
        if (Held(owner, field.Name, token) is { } held && from.Name != "get_" + held.Name && held.GetMethod?.IsPublic == true && held.PropertyType == field.FieldType) return new($"this.{escape(held.Name)}", held.PropertyType);
        // One that only the class sees, which somebody has declared.
        if (!isThere(field) || field.Name.StartsWith('<')) throw new NotPlain();
        _isInside = true;
        return new($"this.{escape(field.Name)}", field.FieldType);
    }

    private Value Static(MethodBase from, MetadataReader reader, int token)
    {
        var (owner, field) = FieldOf(from, reader, token);
        if (!field.IsStatic || !(field.IsPublic && IsSeen(owner) || isThere(field)) || !Usable(owner)) throw new NotPlain();
        return new($"{format(owner)}.{escape(field.Name)}", field.FieldType);
    }

    // ---- Tokens ------------------------------------------------------------------------------------------------------------

    /// <summary>A type of another assembly.</summary>
    public Type? Find(Type from, string assembly, string name) => from.Module.Assembly.GetReferencedAssemblies().Any(a => a.Name == assembly) ? Names.Loaded?.LoadFromAssemblyName(assembly).GetType(name) : null;

    /// <summary>Whose type parameters a signature has: those of a class, and of a method.</summary>
    private readonly record struct Around(Type? Owner, MethodBase? Method);

    private static Type OwnerOf(MethodBase from, MetadataReader reader, EntityHandle handle) => new Names(from.Module.Assembly).Find(reader, handle, new(from.DeclaringType, from)) ?? throw new NotPlain();
    private Type TypeOf(MethodBase from, MetadataReader reader, int token) => OwnerOf(from, reader, MetadataTokens.EntityHandle(token)) is { } t && Usable(t) ? t : throw new NotPlain();

    private static MethodBase Method(MethodBase from, MetadataReader reader, int token)
    {
        var handle = MetadataTokens.EntityHandle(token);
        if (handle.Kind == HandleKind.MethodSpecification)
        {
            var made = reader.GetMethodSpecification((MethodSpecificationHandle)handle);
            return Method(from, reader, MetadataTokens.GetToken(made.Method)) is MethodInfo { IsGenericMethodDefinition: true } open ? open.MakeGenericMethod([.. made.DecodeSignature(new Names(from.Module.Assembly), new(from.DeclaringType, from))]) : throw new NotPlain();
        }
        if (handle.Kind == HandleKind.MethodDefinition)
        {
            var owner = OwnerOf(from, reader, reader.GetMethodDefinition((MethodDefinitionHandle)handle).GetDeclaringType());
            return Methods(owner).FirstOrDefault(m => m.MetadataToken == token) ?? throw new NotPlain();
        }
        if (handle.Kind != HandleKind.MemberReference) throw new NotPlain();
        var reference = reader.GetMemberReference((MemberReferenceHandle)handle);
        var type = OwnerOf(from, reader, reference.Parent);
        if (type.HasElementType) throw new NotPlain();
        var (name, definition) = (reader.GetString(reference.Name), type.IsGenericType ? type.GetGenericTypeDefinition() : type);
        // The signature is one of the class as it is declared.
        var found = Methods(definition).FirstOrDefault(m => m.Name == name && Takes(m)) ?? throw new NotPlain();
        return type == definition || Same(type, from.DeclaringType!) ? found : Methods(type).First(m => m.MetadataToken == found.MetadataToken);

        bool Takes(MethodBase m)
        {
            var taken = m.GetParameters();
            var signature = reference.DecodeMethodSignature(new Names(from.Module.Assembly), new(definition, m));
            return signature.GenericParameterCount == (m.IsGenericMethod ? m.GetGenericArguments().Length : 0) && signature.ParameterTypes.Length == taken.Length && signature.ParameterTypes.Zip(taken).All(static pair => Same(pair.First, pair.Second.ParameterType));
        }
    }

    private static IEnumerable<MethodBase> Methods(Type owner) => owner.GetMethods(Declared).Cast<MethodBase>().Concat(owner.GetConstructors(Declared));

    /// <summary>Finds the types of signatures by their names.</summary>
    private sealed class Names(Assembly assembly) : ISignatureTypeProvider<Type, Around>
    {
        public Type? Find(MetadataReader reader, EntityHandle handle, Around around) => handle.Kind switch
        {
            HandleKind.TypeDefinition => GetTypeFromDefinition(reader, (TypeDefinitionHandle)handle, 0),
            HandleKind.TypeReference => GetTypeFromReference(reader, (TypeReferenceHandle)handle, 0),
            HandleKind.TypeSpecification => GetTypeFromSpecification(reader, around, (TypeSpecificationHandle)handle, 0),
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
        public Type GetGenericMethodParameter(Around around, int index) => around.Method is { IsGenericMethod: true } method && method.GetGenericArguments() is var all && index < all.Length ? all[index] : throw new NotPlain();
        public Type GetGenericTypeParameter(Around around, int index) => around.Owner?.GetGenericArguments() is { } all && index < all.Length ? all[index] : throw new NotPlain();
        public Type GetTypeFromSpecification(MetadataReader reader, Around around, TypeSpecificationHandle handle, byte kind) => reader.GetTypeSpecification(handle).DecodeSignature(this, around);
    }

    public static MetadataLoadContext? Context { get => Names.Loaded; set => Names.Loaded = value; }
}
