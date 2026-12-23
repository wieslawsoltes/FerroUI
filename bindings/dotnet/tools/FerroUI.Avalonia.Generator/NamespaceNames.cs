using System.Reflection;
using System.Reflection.Metadata;
using System.Reflection.PortableExecutable;

namespace FerroUI.Avalonia.Generator;

/// <summary>
/// What a file gets of a namespace it uses, by name: the types, an attribute without its ending too, and the extension methods. A source of which only some
/// members are taken uses the namespaces they name something of.
/// </summary>
internal sealed class NamespaceNames
{
    /// <summary>Extension methods the compiler calls without a name in the source.</summary>
    private static readonly string[] s_unnamed = ["Add", "Deconstruct", "GetAsyncEnumerator", "GetAwaiter", "GetEnumerator"];

    private readonly Dictionary<string, (HashSet<string> Types, HashSet<string> Extensions)> _names = new(StringComparer.Ordinal);

    /// <param name="framework">The assemblies whose public types are seen.</param>
    /// <param name="packages">The official ones, whose internal types their sources name as well.</param>
    /// <param name="written">What is written by hand.</param>
    public NamespaceNames(IEnumerable<string> framework, IEnumerable<string> packages, IEnumerable<RuntimeKernelIndex> written)
    {
        foreach (var path in framework) Read(path, true);
        foreach (var path in packages) Read(path, false);
        foreach (var kernel in written)
        {
            foreach (var type in kernel.DeclaredTypes)
                if (SpaceOf(type) is { } space) Of(space).Types.UnionWith(Forms(type[(space.Length + 1)..EndOf(type)]));
            foreach (var (type, name) in kernel.Extensions)
                if (SpaceOf(type) is { } space) Of(space).Extensions.Add(name);
        }
    }

    /// <summary>Whether something of the namespace may be named. One that is not known here may have any name.</summary>
    /// <param name="space">The namespace.</param>
    /// <param name="words">All names of the source.</param>
    /// <param name="called">Those that are called.</param>
    public bool IsUsed(string space, HashSet<string> words, HashSet<string> called)
        => !_names.TryGetValue(space, out var names) || names.Types.Overlaps(words) || names.Extensions.Overlaps(called) || names.Extensions.Overlaps(s_unnamed);

    /// <summary>Where the name of the outermost type ends in a full name.</summary>
    private static int EndOf(string type) => type.IndexOfAny(['+', '`']) is >= 0 and var at ? at : type.Length;

    private static string? SpaceOf(string type) => type.LastIndexOf('.', EndOf(type) - 1) is > 0 and var dot ? type[..dot] : null;

    private (HashSet<string> Types, HashSet<string> Extensions) Of(string space)
    {
        if (!_names.TryGetValue(space, out var names)) _names[space] = names = (new(StringComparer.Ordinal), new(StringComparer.Ordinal));
        return names;
    }

    private static string[] Forms(string name) => name.EndsWith("Attribute", StringComparison.Ordinal) ? [name, name[..^9]] : [name];

    private void Read(string path, bool isOnlyPublic)
    {
        using var image = new PEReader(File.OpenRead(path));
        if (!image.HasMetadata) return;
        var reader = image.GetMetadataReader();
        foreach (var handle in reader.TypeDefinitions)
        {
            var type = reader.GetTypeDefinition(handle);
            var seen = type.Attributes & TypeAttributes.VisibilityMask;
            if (type.Namespace.IsNil || seen != TypeAttributes.Public && (isOnlyPublic || seen != TypeAttributes.NotPublic)) continue;
            var (types, extensions) = Of(reader.GetString(type.Namespace));
            types.UnionWith(Forms(reader.GetString(type.Name).Split('`')[0]));
            if (!IsExtension(reader, type.GetCustomAttributes())) continue;
            foreach (var method in type.GetMethods().Select(reader.GetMethodDefinition)) if (IsExtension(reader, method.GetCustomAttributes())) extensions.Add(reader.GetString(method.Name));
        }
    }

    private static bool IsExtension(MetadataReader reader, CustomAttributeHandleCollection attributes) => attributes.Any(one =>
    {
        var made = reader.GetCustomAttribute(one).Constructor;
        var type = made.Kind == HandleKind.MethodDefinition ? reader.GetMethodDefinition((MethodDefinitionHandle)made).GetDeclaringType() : reader.GetMemberReference((MemberReferenceHandle)made).Parent;
        return type.Kind switch
        {
            HandleKind.TypeDefinition => reader.StringComparer.Equals(reader.GetTypeDefinition((TypeDefinitionHandle)type).Name, "ExtensionAttribute"),
            HandleKind.TypeReference => reader.StringComparer.Equals(reader.GetTypeReference((TypeReferenceHandle)type).Name, "ExtensionAttribute"),
            _ => false,
        };
    });
}
