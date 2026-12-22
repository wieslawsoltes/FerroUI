using System;
using System.Collections.Generic;
using System.Diagnostics.Tracing;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Reflection.Metadata;
using System.Reflection.Metadata.Ecma335;
using System.Reflection.PortableExecutable;
using System.Threading;

namespace FerroUI.Avalonia.Budgets;

/// <summary>Hears which methods .NET compiles, and writes them for crossgen2 (<c>--mibc</c>, <c>--partial</c>): a file for each assembly of the program with
/// the methods whose machine code has to be there, so that an assembly has the code of the start and no other (<c>compiled</c>).</summary>
internal sealed class Compiled : EventListener
{
    private readonly HashSet<nint> _heard = [];

    protected override void OnEventSourceCreated(EventSource source)
    {
        if (source.Name == "Microsoft-Windows-DotNETRuntime") EnableEvents(source, EventLevel.Verbose, (EventKeywords)0x10);
    }

    protected override void OnEventWritten(EventWrittenEventArgs told)
    {
        // A method that was compiled now and is none the run time made: it has a place in an assembly.
        if (told.EventId == 143 && told.Payload is [ulong method, _, _, _, _, uint flags, ..] && (flags & 9) == 8) lock (_heard) _heard.Add((nint)method);
    }

    /// <summary>Writes the files of what <paramref name="run"/> needs into a folder.</summary>
    public int Write(string folder, Action run)
    {
        run();
        // The events come from a thread of their own, some time later.
        for (int before = -1, now; before != (now = _heard.Count); before = now) Thread.Sleep(500);
        Dispose();
        nint[] all;
        lock (_heard) all = [.. _heard];
        var core = typeof(object).Assembly;
        var known = core.GetType("System.RuntimeType")!.GetMethod("GetMethodBase", BindingFlags.NonPublic | BindingFlags.Static, [core.GetType("System.IRuntimeMethodInfo")!])!;
        var info = typeof(RuntimeMethodHandle).GetMethod("GetMethodInfo", BindingFlags.NonPublic | BindingFlags.Instance)!;
        var methods = all.Select(one => (MethodBase?)known.Invoke(null, [info.Invoke(RuntimeMethodHandle.FromIntPtr(one), null)])).OfType<MethodBase>().Where(static one => one.DeclaringType != null && Homes(one).Any());
        Directory.CreateDirectory(folder);
        int left = 0;
        foreach (var home in methods.GroupBy(Home))
        {
            var file = new Profile(home.Key);
            left += home.Count(one => !file.Add(one));
            file.Write(Path.Combine(folder, home.Key + ".mibc"));
            Console.WriteLine($"{home.Key}: {home.Count()} methods");
        }
        Console.WriteLine($"{all.Length} methods were compiled, {left} have no form in a file");
        return 0;
    }

    /// <summary>The assembly that has the code: the last one of those the method and its type arguments are of, which knows the others.</summary>
    private static string Home(MethodBase method)
    {
        string[] all = [.. Homes(method).Distinct()];
        return all.FirstOrDefault(one => all.All(other => other == one || AppDomain.CurrentDomain.GetAssemblies().First(known => known.GetName().Name == one).GetReferencedAssemblies().Any(known => known.Name == other))) ?? all[0];
    }

    private static IEnumerable<string> Homes(MethodBase method)
        => Types(method.DeclaringType!).Concat(method.IsGenericMethod ? method.GetGenericArguments().SelectMany(Types) : []).Select(static one => one.Assembly.GetName().Name!)
            .Where(static name => !name.StartsWith("System.", StringComparison.Ordinal) && !name.StartsWith("Microsoft.", StringComparison.Ordinal));

    private static IEnumerable<Type> Types(Type type) => type.HasElementType ? Types(type.GetElementType()!) : type.IsGenericType ? type.GetGenericArguments().SelectMany(Types).Prepend(type) : [type];

    /// <summary>One file: an assembly with a method that names all others, as `dotnet-pgo` writes it.</summary>
    private sealed class Profile
    {
        private readonly MetadataBuilder _data = new();
        private readonly Dictionary<string, AssemblyReferenceHandle> _assemblies = [];
        private readonly Dictionary<Type, EntityHandle> _types = [];
        private readonly BlobBuilder _bodies = new();
        private readonly InstructionEncoder _all = new(new BlobBuilder());
        private readonly string _name;

        public Profile(string name)
        {
            _name = name;
            _data.AddModule(0, _data.GetOrAddString(name + ".mibc"), _data.GetOrAddGuid(new Guid("6f1e4f5a-0c39-4d3e-9a51-7f0f1f0b7c11")), default, default);
            _data.AddAssembly(_data.GetOrAddString(name + ".mibc"), new Version(0, 0, 0, 0), default, default, default, AssemblyHashAlgorithm.None);
            _data.AddTypeDefinition(default, default, _data.GetOrAddString("<Module>"), default, MetadataTokens.FieldDefinitionHandle(1), MetadataTokens.MethodDefinitionHandle(1));
        }

        public bool Add(MethodBase method)
        {
            try
            {
                var token = Of(method);
                _all.OpCode(ILOpCode.Ldtoken);
                _all.Token(token);
                _all.OpCode(ILOpCode.Pop);
                return true;
            }
            catch (NotSupportedException) { return false; }
        }

        public void Write(string path)
        {
            _all.OpCode(ILOpCode.Ret);
            var bodies = new MethodBodyStreamEncoder(_bodies);
            var methods = Method("Methods", bodies, _all);
            var names = new InstructionEncoder(new BlobBuilder());
            names.LoadString(_data.GetOrAddUserString(_name + ";"));
            names.OpCode(ILOpCode.Ldtoken);
            names.Token(methods);
            names.OpCode(ILOpCode.Pop);
            names.OpCode(ILOpCode.Ret);
            Method("AssemblyDictionary", bodies, names);
            var file = new BlobBuilder();
            new ManagedPEBuilder(PEHeaderBuilder.CreateLibraryHeader(), new MetadataRootBuilder(_data), _bodies).Serialize(file);
            using var to = File.Create(path);
            file.WriteContentTo(to);
        }

        private MethodDefinitionHandle Method(string name, MethodBodyStreamEncoder bodies, InstructionEncoder code)
        {
            var signature = new BlobBuilder();
            new BlobEncoder(signature).MethodSignature().Parameters(0, static back => back.Void(), static _ => { });
            return _data.AddMethodDefinition(MethodAttributes.Public | MethodAttributes.Static, MethodImplAttributes.IL, _data.GetOrAddString(name), _data.GetOrAddBlob(signature), bodies.AddMethodBody(code, 8), MetadataTokens.ParameterHandle(1));
        }

        private EntityHandle Of(MethodBase method)
        {
            // The names and types of a method are those of its definition.
            var plain = method.Module.ResolveMethod(method.MetadataToken)!;
            var parameters = plain.GetParameters();
            var signature = new BlobBuilder();
            new BlobEncoder(signature).MethodSignature(SignatureCallingConvention.Default, plain.IsGenericMethod ? plain.GetGenericArguments().Length : 0, !plain.IsStatic).Parameters(parameters.Length, out var back, out var all);
            if (plain is MethodInfo { ReturnParameter: var returned } && returned.ParameterType != typeof(void))
            {
                Modified(back.CustomModifiers(), returned);
                Sign(back.Type(returned.ParameterType.IsByRef), returned.ParameterType);
            }
            else
            {
                if (plain is MethodInfo { ReturnParameter: var none }) Modified(back.CustomModifiers(), none);
                back.Void();
            }
            foreach (var one in parameters)
            {
                var to = all.AddParameter();
                Modified(to.CustomModifiers(), one);
                Sign(to.Type(one.ParameterType.IsByRef), one.ParameterType);
            }
            EntityHandle made = _data.AddMemberReference(Of(method.DeclaringType!), _data.GetOrAddString(plain.Name), _data.GetOrAddBlob(signature));
            if (!method.IsGenericMethod) return made;
            var given = new BlobBuilder();
            Give(new BlobEncoder(given).MethodSpecificationSignature(method.GetGenericArguments().Length), method.GetGenericArguments(), plain.GetGenericArguments());
            return _data.AddMethodSpecification(made, _data.GetOrAddBlob(given));
        }

        private void Modified(CustomModifiersEncoder to, ParameterInfo one)
        {
            foreach (var required in one.GetRequiredCustomModifiers()) to = to.AddModifier(Of(required), isOptional: false);
            foreach (var optional in one.GetOptionalCustomModifiers()) to = to.AddModifier(Of(optional), isOptional: true);
        }

        /// <summary>Code that all objects share is asked for with a type that may stand there.</summary>
        private void Give(GenericTypeArgumentsEncoder to, Type[] given, Type[] parameters)
        {
            for (int i = 0; i < given.Length; i++)
                Sign(to.AddArgument(), given[i].FullName != "System.__Canon" ? given[i] : parameters[i].GetGenericParameterConstraints().FirstOrDefault(static one => !one.ContainsGenericParameters) ?? typeof(object));
        }

        private EntityHandle Of(Type type)
        {
            if (_types.TryGetValue(type, out var known)) return known;
            if (type.HasElementType || type is { IsGenericType: true, IsGenericTypeDefinition: false })
            {
                var signature = new BlobBuilder();
                Sign(new BlobEncoder(signature).TypeSpecificationSignature(), type);
                return _types[type] = _data.AddTypeSpecification(_data.GetOrAddBlob(signature));
            }
            var assembly = type.Assembly.GetName();
            if (type.DeclaringType is null && !_assemblies.ContainsKey(assembly.Name!))
                _assemblies[assembly.Name!] = _data.AddAssemblyReference(_data.GetOrAddString(assembly.Name!), assembly.Version!, default, assembly.GetPublicKeyToken() is { Length: > 0 } key ? _data.GetOrAddBlob(key) : default, default, default);
            EntityHandle scope = type.DeclaringType is { } outer ? Of(outer) : _assemblies[assembly.Name!];
            return _types[type] = _data.AddTypeReference(scope, type.IsNested || type.Namespace is null ? default : _data.GetOrAddString(type.Namespace), _data.GetOrAddString(type.Name));
        }

        private void Sign(SignatureTypeEncoder to, Type type)
        {
            if (type.IsByRef) type = type.GetElementType()!;
            if (type.IsFunctionPointer) throw new NotSupportedException();
            if (type.IsGenericTypeParameter) to.GenericTypeParameter(type.GenericParameterPosition);
            else if (type.IsGenericMethodParameter) to.GenericMethodTypeParameter(type.GenericParameterPosition);
            else if (type == typeof(void*)) to.VoidPointer();
            else if (type.IsPointer) Sign(to.Pointer(), type.GetElementType()!);
            else if (type.IsSZArray) Sign(to.SZArray(), type.GetElementType()!);
            else if (type.IsArray) to.Array(of => Sign(of, type.GetElementType()!), shape => shape.Shape(type.GetArrayRank(), [], [.. new int[type.GetArrayRank()]]));
            else if (type.IsGenericType)
            {
                var plain = type.GetGenericTypeDefinition();
                Give(to.GenericInstantiation(Of(plain), type.GetGenericArguments().Length, type.IsValueType), type.GetGenericArguments(), plain.GetGenericArguments());
            }
            else if (type == typeof(object)) to.Object();
            else if (type == typeof(string)) to.String();
            else if (type == typeof(nint)) to.IntPtr();
            else if (type == typeof(nuint)) to.UIntPtr();
            else if (type.IsPrimitive) to.PrimitiveType(Enum.Parse<PrimitiveTypeCode>(type.Name));
            else to.Type(Of(type), type.IsValueType);
        }
    }
}

/// <summary>Hears which types .NET loads: how many there are of each generic type, and how long that takes with the events themselves (<c>types</c>).</summary>
internal sealed class Loaded : EventListener
{
    private readonly Dictionary<string, int> _names = [];
    private readonly Dictionary<long, (int Depth, DateTime Since)> _threads = [];
    private TimeSpan _took;

    protected override void OnEventSourceCreated(EventSource source)
    {
        if (source.Name == "Microsoft-Windows-DotNETRuntime") EnableEvents(source, EventLevel.Informational, (EventKeywords)0x8000000000);
    }

    protected override void OnEventWritten(EventWrittenEventArgs told)
    {
        if (told.EventId is not (73 or 74)) return;
        lock (_names)
        {
            var (depth, since) = _threads.GetValueOrDefault(told.OSThreadId);
            if (told.EventId == 73) _threads[told.OSThreadId] = (depth + 1, depth == 0 ? told.TimeStamp : since);
            else if (depth > 0)
            {
                _threads[told.OSThreadId] = (depth - 1, since);
                if (depth == 1) _took += told.TimeStamp - since;
                if (told.Payload is [_, _, _, _, string name, ..]) _names[name] = _names.GetValueOrDefault(name) + 1;
            }
        }
    }

    public int Report(Action run)
    {
        run();
        for (int before = -1, now; before != (now = _names.Count); before = now) Thread.Sleep(500);
        Dispose();
        lock (_names)
        {
            Console.WriteLine(FormattableString.Invariant($"{_names.Count} types were loaded, in {_took.TotalMilliseconds:0.0} ms with the events"));
            foreach (var family in _names.Keys.GroupBy(static name => name.IndexOfAny(['`', '[', '*', '&']) is > 0 and var end ? name[..end] : "(no generic type)").OrderByDescending(static family => family.Count()).Take(60)) Console.WriteLine($"{family.Count(),6}  {family.Key}");
        }
        return 0;
    }
}
