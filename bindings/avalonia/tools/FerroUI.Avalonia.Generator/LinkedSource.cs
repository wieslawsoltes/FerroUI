using System.Text.RegularExpressions;
using System.Xml.Linq;

namespace FerroUI.Avalonia.Generator;

/// <summary>The upstream files that the projects compile unchanged: <c>links.props</c>, which the projects import too.</summary>
internal sealed partial class LinkedSource
{
    internal static readonly string[] Symbols = ["NET", "AVALONIA_REMOTE_PROTOCOL", .. Enumerable.Range(5, 7).Select(static version => $"NET{version}_0_OR_GREATER")];

    private readonly Dictionary<string, string[]> _files;
    private readonly string _root;

    private LinkedSource(Dictionary<string, string[]> files, string root) => (_files, _root) = (files, root);

    public static LinkedSource Load(string list, string root)
        => new(XDocument.Load(list).Root!.Elements("ItemGroup").ToDictionary(
            static group => group.Attribute("Condition")!.Value.Split('\'')[3],
            static group => group.Elements("Linked").Select(static link => link.Attribute("Include")!.Value).ToArray()), root);

    /// <summary>The linked files of a project, with the types each declares.</summary>
    public IEnumerable<(string File, HashSet<string> Types)> Files(string project)
    {
        foreach (var file in _files.GetValueOrDefault(project, []))
        {
            var one = new RuntimeKernelIndex();
            one.Add(Path.Combine(_root, file), Symbols);
            yield return (file, one.DeclaredTypes);
        }
    }

    /// <summary>The words of all that is compiled with the internals of the packages: their own files, the files of the original they have, and the tests.</summary>
    public HashSet<string> Words(string shim, IEnumerable<string> taken)
    {
        static IEnumerable<string> Under(string directory) => Directory.Exists(directory) ? Directory.GetFiles(directory, "*.cs", SearchOption.AllDirectories)
            .Where(static file => !file.Replace('\\', '/').Split('/').Any(static part => part is "Generated" or "obj" or "bin")) : [];
        var words = new HashSet<string>(StringComparer.Ordinal);
        var known = words.GetAlternateLookup<ReadOnlySpan<char>>();
        foreach (var file in Under(Path.Combine(shim, "src")).Concat(Under(Path.Combine(shim, "tests"))).Concat(Under(Path.Combine(_root, "..", "tests"))).Concat(_files.Values.SelectMany(static files => files).Concat(taken).Select(file => Path.Combine(_root, file))))
        {
            var text = File.ReadAllText(file).AsSpan();
            foreach (var word in Word().EnumerateMatches(text)) known.Add(text.Slice(word.Index, word.Length));
        }
        return words;
    }

    [GeneratedRegex(@"[A-Za-z_]\w*")]
    private static partial Regex Word();

    /// <summary>Takes what the linked files of a project declare as whole types: upstream types are written there, not here.</summary>
    public void Declare(string project, RuntimeKernelIndex kernel)
    {
        var linked = new RuntimeKernelIndex();
        foreach (var file in _files.GetValueOrDefault(project, []))
        {
            var path = Path.Combine(_root, file);
            if (!File.Exists(path)) throw new FileNotFoundException($"{path} is missing. Run: git submodule update --init --checkout third_party/Avalonia");
            linked.Add(path, Symbols);
        }
        kernel.LinkedTypes.UnionWith(linked.DeclaredTypes);
        kernel.DeclaredTypes.UnionWith(linked.DeclaredTypes);
    }
}
