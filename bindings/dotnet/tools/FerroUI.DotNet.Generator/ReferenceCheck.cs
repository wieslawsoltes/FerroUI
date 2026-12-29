using System.Reflection.Metadata;
using System.Reflection.Metadata.Ecma335;
using System.Reflection.PortableExecutable;

namespace FerroUI.DotNet.Generator;

/// <summary>Compares what compiled libraries ask of the assemblies with what the shim has: a library that was built for
/// the official assemblies loads only if each type and member it names is there.</summary>
internal static class ReferenceCheck
{
    private sealed record TypeFacts(string Assembly, string Name, string? Base, HashSet<string> Members, HashSet<string> Empty);

    /// <summary>Prints each type and member that a library in the folder names and the shim in it lacks, and with the official
    /// assemblies each one that does nothing here and something there.</summary>
    public static int Run(string folder, string? official)
    {
        var working = official is null ? new HashSet<string>() : Directory.GetFiles(official, "*.dll").SelectMany(Working).ToHashSet();
        var types = new Dictionary<string, TypeFacts>();
        var forwarded = new HashSet<string>();
        var shim = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        var libraries = new List<string>();
        foreach (var path in Directory.GetFiles(folder, "*.dll"))
        {
            using var image = new PEReader(File.OpenRead(path));
            if (!image.HasMetadata) continue;
            var reader = image.GetMetadataReader();
            string name = reader.GetString(reader.GetAssemblyDefinition().Name);
            if (!IsShim(reader)) { libraries.Add(path); continue; }
            shim.Add(name);
            foreach (var handle in reader.TypeDefinitions)
            {
                var type = reader.GetTypeDefinition(handle);
                var members = new HashSet<string>();
                var empty = new HashSet<string>();
                foreach (var method in type.GetMethods())
                {
                    var definition = reader.GetMethodDefinition(method);
                    string key = Key(reader.GetString(definition.Name), reader.GetBlobReader(definition.Signature));
                    members.Add(key);
                    if (IsEmpty(image, reader, definition)) empty.Add(key);
                }
                foreach (var field in type.GetFields()) members.Add(reader.GetString(reader.GetFieldDefinition(field).Name));
                string full = Name(reader, handle);
                types[full] = new(name, full, BaseOf(reader, type.BaseType), members, empty);
            }
            foreach (var handle in reader.ExportedTypes) forwarded.Add(Full(reader, reader.GetExportedType(handle).Namespace, reader.GetExportedType(handle).Name));
        }

        int missing = 0;
        var idle = new HashSet<string>();
        foreach (var path in libraries)
        {
            using var image = new PEReader(File.OpenRead(path));
            var reader = image.GetMetadataReader();
            var lacks = new SortedSet<string>();
            foreach (var handle in reader.TypeReferences)
                if (OfShim(reader, handle, shim) && !types.ContainsKey(Name(reader, handle)) && !forwarded.Contains(Name(reader, handle))) lacks.Add(Name(reader, handle));
            foreach (var handle in reader.MemberReferences)
            {
                var member = reader.GetMemberReference(handle);
                var parent = member.Parent;
                if (parent.Kind == HandleKind.TypeSpecification)
                {
                    var blob = reader.GetBlobReader(reader.GetTypeSpecification((TypeSpecificationHandle)parent).Signature);
                    if (blob.ReadSignatureTypeCode() != SignatureTypeCode.GenericTypeInstance) continue;
                    blob.ReadCompressedInteger();
                    parent = blob.ReadTypeHandle();
                }
                if (parent.Kind != HandleKind.TypeReference || !OfShim(reader, (TypeReferenceHandle)parent, shim)) continue;
                string owner = Name(reader, (TypeReferenceHandle)parent), name = reader.GetString(member.Name);
                if (!types.ContainsKey(owner))
                {
                    if (!forwarded.Contains(owner)) lacks.Add($"{owner}.{Key(name, reader.GetBlobReader(member.Signature))}");
                    continue;
                }
                string key = member.GetKind() == MemberReferenceKind.Method ? Key(name, reader.GetBlobReader(member.Signature)) : name;
                bool known = false;
                for (string? at = owner; at != null && !known; at = types.TryGetValue(at, out var facts) ? facts.Base : null)
                    known = types.TryGetValue(at, out var found) ? found.Members.Contains(key) : IsOf(at, name);
                if (!known) lacks.Add($"{owner}.{key}");
                else if (types[owner].Empty.Contains(key) && working.Contains($"{owner}.{key}")) idle.Add($"{owner}.{key}");
            }
            missing += lacks.Count;
            if (lacks.Count == 0) continue;
            Console.WriteLine($"{Path.GetFileNameWithoutExtension(path)}: {lacks.Count}");
            foreach (var one in lacks) Console.WriteLine("  " + one);
        }
        foreach (var one in idle.Order(StringComparer.Ordinal)) Console.WriteLine("  does nothing: " + one);
        Console.WriteLine($"{idle.Count} members do nothing here");
        var all = types.Values.SelectMany(type => type.Empty.Select(member => (type.Assembly, Member: $"{type.Name}.{member}"))).Where(pair => working.Contains(pair.Member)).ToList();
        foreach (var (assembly, member) in all.Order()) Console.WriteLine($"  idle in {assembly}: {member}");
        Console.WriteLine($"{all.Count} members of the package do nothing that do something in the official assemblies");
        Console.WriteLine($"{missing} types and members are missing in {shim.Count} assemblies for {libraries.Count} libraries");
        return missing == 0 ? 0 : 1;
    }

    /// <summary>Whether a base class outside the shim has the member: those of the roots are known, others are taken to.</summary>
    private static bool IsOf(string type, string member) => type switch
    {
        "System.Object" or "System.ValueType" or "System.Enum" => member is "ToString" or "Equals" or "GetHashCode" or "GetType" or "ReferenceEquals" or "HasFlag",
        "System.MulticastDelegate" or "System.Delegate" => member is ".ctor" or "Invoke" or "BeginInvoke" or "EndInvoke",
        _ => true,
    };

    /// <summary>Whether a method only returns nothing, the default value or what its base class does.</summary>
    private static bool IsEmpty(PEReader image, MetadataReader reader, MethodDefinition method)
    {
        if (method.RelativeVirtualAddress == 0) return false;
        var code = image.GetMethodBody(method.RelativeVirtualAddress).GetILBytes()!;
        bool isConstructor = reader.GetString(method.Name) == ".ctor";
        // A constructor calls the one of its base class with nothing.
        if (isConstructor) return method.GetParameters().Count > 0 && !code.Any(op => op is 0x7D or 0x80) && code.Count(op => op == 0x28) <= 1 && code.Length <= 24;
        return code.Length <= 2 || code.Length <= 14 && code.All(op => op is not (0x28 or 0x6F or 0x7B or 0x7E or 0x7D or 0x80 or 0x73 or 0x72));
    }

    /// <summary>The methods of an official assembly that do something.</summary>
    private static IEnumerable<string> Working(string path)
    {
        using var image = new PEReader(File.OpenRead(path));
        if (!image.HasMetadata) yield break;
        var reader = image.GetMetadataReader();
        foreach (var handle in reader.TypeDefinitions)
            foreach (var methodHandle in reader.GetTypeDefinition(handle).GetMethods())
            {
                var method = reader.GetMethodDefinition(methodHandle);
                if (method.RelativeVirtualAddress == 0) continue;
                var code = image.GetMethodBody(method.RelativeVirtualAddress).GetILBytes()!;
                if (code.Any(op => op is 0x28 or 0x6F or 0x7B or 0x7E or 0x7D or 0x80 or 0x73 or 0x72))
                    yield return $"{Name(reader, handle)}.{Key(reader.GetString(method.Name), reader.GetBlobReader(method.Signature))}";
            }
    }

    private static bool IsShim(MetadataReader reader)
    {
        foreach (var handle in reader.GetAssemblyDefinition().GetCustomAttributes())
        {
            var blob = reader.GetBlobBytes(reader.GetCustomAttribute(handle).Value);
            if (System.Text.Encoding.UTF8.GetString(blob).Contains("-preview.") || System.Text.Encoding.UTF8.GetString(blob).Contains("-ferroui.")) return true;
        }
        return false;
    }

    private static string Key(string name, BlobReader signature)
    {
        var header = signature.ReadSignatureHeader();
        int arity = header.IsGeneric ? signature.ReadCompressedInteger() : 0;
        return $"{name}{(arity > 0 ? "`" + arity : "")}({signature.ReadCompressedInteger()})";
    }

    private static string Full(MetadataReader reader, StringHandle space, StringHandle name)
        => space.IsNil ? reader.GetString(name) : reader.GetString(space) + "." + reader.GetString(name);

    private static string Name(MetadataReader reader, TypeDefinitionHandle handle)
    {
        var type = reader.GetTypeDefinition(handle);
        return type.GetDeclaringType() is { IsNil: false } outer ? Name(reader, outer) + "+" + reader.GetString(type.Name) : Full(reader, type.Namespace, type.Name);
    }

    private static string Name(MetadataReader reader, TypeReferenceHandle handle)
    {
        var type = reader.GetTypeReference(handle);
        return type.ResolutionScope.Kind == HandleKind.TypeReference ? Name(reader, (TypeReferenceHandle)type.ResolutionScope) + "+" + reader.GetString(type.Name) : Full(reader, type.Namespace, type.Name);
    }

    private static bool OfShim(MetadataReader reader, TypeReferenceHandle handle, HashSet<string> shim)
    {
        var scope = reader.GetTypeReference(handle).ResolutionScope;
        return scope.Kind switch
        {
            HandleKind.TypeReference => OfShim(reader, (TypeReferenceHandle)scope, shim),
            HandleKind.AssemblyReference => shim.Contains(reader.GetString(reader.GetAssemblyReference((AssemblyReferenceHandle)scope).Name)),
            _ => false,
        };
    }

    private static string? BaseOf(MetadataReader reader, EntityHandle handle)
    {
        if (handle.IsNil) return null;
        if (handle.Kind == HandleKind.TypeSpecification)
        {
            var blob = reader.GetBlobReader(reader.GetTypeSpecification((TypeSpecificationHandle)handle).Signature);
            if (blob.ReadSignatureTypeCode() != SignatureTypeCode.GenericTypeInstance) return null;
            blob.ReadCompressedInteger();
            handle = blob.ReadTypeHandle();
        }
        return handle.Kind switch
        {
            HandleKind.TypeDefinition => Name(reader, (TypeDefinitionHandle)handle),
            HandleKind.TypeReference => Name(reader, (TypeReferenceHandle)handle),
            _ => null,
        };
    }
}
