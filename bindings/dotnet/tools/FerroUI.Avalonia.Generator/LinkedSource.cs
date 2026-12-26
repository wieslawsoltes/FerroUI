using System.Text.RegularExpressions;
using System.Xml.Linq;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.CSharp.Syntax;

namespace FerroUI.Avalonia.Generator;

/// <summary>The upstream files of the projects (<c>links.props</c>), and those of them that are compiled unchanged (<c>whole.props</c>). The projects import both.</summary>
internal sealed partial class LinkedSource
{
    internal static readonly string[] Symbols = ["NET", "AVALONIA_REMOTE_PROTOCOL", .. Enumerable.Range(5, 7).Select(static version => $"NET{version}_0_OR_GREATER")];

    private readonly Dictionary<string, string[]> _files;
    private readonly string _root;

    /// <summary>The files of which the members are taken that the generator does not write (<see cref="NeededSource"/>), with their projects.</summary>
    public (string Project, string File)[] Needed { get; }

    private LinkedSource(string list, HashSet<string> whole, string root)
    {
        var groups = XDocument.Load(list).Root!.Elements("ItemGroup").ToDictionary(static group => group.Attribute("Condition")!.Value.Split('\'')[3]);
        var files = groups.ToDictionary(static group => group.Key, static group => group.Value.Elements("Linked").Select(static link => link.Attribute("Include")!.Value).ToArray());
        _files = files.ToDictionary(static of => of.Key, of => of.Value.Where(whole.Contains).ToArray());
        Needed = [.. files.SelectMany(static of => of.Value.Select(file => (of.Key, file))).Where(one => !whole.Contains(one.file))];
        _root = root;
    }

    public static LinkedSource Load(string list, string wholeList, string root)
        => new(list, XDocument.Load(wholeList).Descendants("Whole").Select(static file => file.Attribute("Include")!.Value).ToHashSet(StringComparer.Ordinal), root);

    /// <summary>The words of all that is compiled with the internals of the packages: their own files, the files of the original they have, the tests and the themes. A test project
    /// that compiles a file of the original itself needs none of its methods here.</summary>
    public HashSet<string> Words(string shim)
    {
        static IEnumerable<string> Under(string directory, string form = "*.cs") => Directory.Exists(directory) ? Directory.GetFiles(directory, form, SearchOption.AllDirectories)
            .Where(static file => !file.Replace('\\', '/').Split('/').Any(static part => part is "Generated" or "obj" or "bin")) : [];
        // The official tests are those the test projects compile: the others need what this package does not have.
        static IEnumerable<string> Matching(string pattern) => Path.GetFileName(pattern) is var form && form.Contains('*')
            ? Path.GetDirectoryName(pattern)! is var directory && directory.EndsWith("**", StringComparison.Ordinal) ? Under(directory[..^2], form) : Directory.Exists(directory) ? Directory.GetFiles(directory, form) : [] : File.Exists(pattern) ? [pattern] : [];
        static IEnumerable<string> Compiled(string project)
        {
            var files = new HashSet<string>(StringComparer.Ordinal);
            foreach (var compile in XDocument.Load(project).Descendants("Compile"))
                if (compile.Attribute("Include") is { } include) files.UnionWith(Matching(Path.GetFullPath(include.Value, Path.GetDirectoryName(project)!)));
                else if (compile.Attribute("Remove") is { } remove) files.ExceptWith(Matching(Path.GetFullPath(remove.Value, Path.GetDirectoryName(project)!)));
            return files;
        }
        var words = new HashSet<string>(StringComparer.Ordinal);
        var known = words.GetAlternateLookup<ReadOnlySpan<char>>();
        foreach (var project in Under(Path.Combine(shim, "tests"), "*.csproj"))
        {
            var (theirs, own) = (new HashSet<string>(StringComparer.Ordinal), new HashSet<string>(StringComparer.Ordinal));
            foreach (var file in Compiled(project))
            {
                var text = File.ReadAllText(file);
                Add(theirs, text);
                if (file.StartsWith(Path.GetFullPath(_root) + Path.DirectorySeparatorChar, StringComparison.Ordinal))
                    own.UnionWith(CSharpSyntaxTree.ParseText(text, new CSharpParseOptions(preprocessorSymbols: Symbols)).GetRoot().DescendantNodes().OfType<MethodDeclarationSyntax>().Select(static method => method.Identifier.Text));
            }
            words.UnionWith(theirs.Except(own));
        }
        foreach (var file in Under(Path.Combine(shim, "src")).Concat(Under(Path.Combine(shim, "tests"))).Concat(_files.Values.SelectMany(static files => files).Select(file => Path.Combine(_root, file))).Concat(Under(_root, "*.*axaml")).Concat(Under(_root, "*.xaml")))
        {
            var text = File.ReadAllText(file).AsSpan();
            foreach (var word in Word().EnumerateMatches(text)) known.Add(text.Slice(word.Index, word.Length));
        }
        return words;
    }

    /// <summary>Adds the words of a text.</summary>
    public static void Add(HashSet<string> words, string text)
    {
        foreach (var word in Word().EnumerateMatches(text)) words.Add(text.Substring(word.Index, word.Length));
    }

    /// <summary>A word, or all of a line that names no member: a comment, and one that says which namespace a file uses.</summary>
    [GeneratedRegex(@"^[ \t]*(?://(?!/)[^\n]*|(?:global )?using [\w.]+;)|[A-Za-z_]\w*", RegexOptions.Multiline)]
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
