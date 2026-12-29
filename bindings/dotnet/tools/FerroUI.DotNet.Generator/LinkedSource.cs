using System.Text.RegularExpressions;
using System.Xml.Linq;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.CSharp.Syntax;

namespace FerroUI.DotNet.Generator;

/// <summary>The reference source files of the projects (<c>links.props</c>), and those projected whole (<c>whole.props</c>).</summary>
internal sealed partial class LinkedSource
{
    internal static string[] Symbols =>
    [
        "NET",
        ProjectionProfile.Current.Source.RemoteProtocolDefine,
        ProjectionProfile.Current.Target.RemoteProtocolDefine,
        .. Enumerable.Range(5, 7).Select(static version => $"NET{version}_0_OR_GREATER"),
    ];

    private readonly Dictionary<string, string[]> _files;
    private readonly string _root;

    /// <summary>The files of which the members are taken that the generator does not write (<see cref="NeededSource"/>), with their source assembly names.</summary>
    public (string Project, string File)[] Needed { get; }

    public string[] WholeFilesOf(string sourceAssembly) => _files.GetValueOrDefault(sourceAssembly, []);

    private LinkedSource(string list, HashSet<string> whole, string root, ProjectionProfile repoProfile)
    {
        var groups = XDocument.Load(list).Root!.Elements("ItemGroup")
            .ToDictionary(group => repoProfile.MapAssemblyToSource(group.Attribute("Condition")!.Value.Split('\'')[3]));
        var files = groups.ToDictionary(static group => group.Key, static group => group.Value.Elements("Linked").Select(static link => link.Attribute("Include")!.Value).ToArray());
        _files = files.ToDictionary(static of => of.Key, of => of.Value.Where(whole.Contains).ToArray());
        Needed = [.. files.SelectMany(static of => of.Value.Select(file => (of.Key, file))).Where(one => !whole.Contains(one.file))];
        _root = root;
    }

    public static LinkedSource Load(string list, string wholeList, string root, ProjectionProfile repoProfile)
        => new(list, XDocument.Load(wholeList).Descendants("Whole").Select(static file => file.Attribute("Include")!.Value).ToHashSet(StringComparer.Ordinal), root, repoProfile);

    /// <summary>The words of all that is compiled with the internals of the packages: their own files, whole linked files, tests, and themes.</summary>
    public HashSet<string> Words(string shim, ProjectionProfile repoProfile)
    {
        static IEnumerable<string> Under(string directory, string form = "*.cs") => Directory.Exists(directory) ? Directory.GetFiles(directory, form, SearchOption.AllDirectories)
            .Where(static file => !file.Replace('\\', '/').Split('/').Any(static part => part is "Generated" or "obj" or "bin")) : [];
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
        foreach (var project in Under(Path.Combine(shim, "tests"), "*.csproj"))
        {
            var (theirs, own) = (new HashSet<string>(StringComparer.Ordinal), new HashSet<string>(StringComparer.Ordinal));
            foreach (var file in Compiled(project))
            {
                var text = File.ReadAllText(file);
                Add(theirs, text);
                if (!string.IsNullOrEmpty(_root) && file.StartsWith(Path.GetFullPath(_root) + Path.DirectorySeparatorChar, StringComparison.Ordinal))
                    own.UnionWith(CSharpSyntaxTree.ParseText(text, new CSharpParseOptions(preprocessorSymbols: Symbols)).GetRoot().DescendantNodes().OfType<MethodDeclarationSyntax>().Select(static method => method.Identifier.Text));
            }
            words.UnionWith(theirs.Except(own));
        }
        var sources = Under(Path.Combine(shim, "src")).Concat(Under(Path.Combine(shim, "tests")));
        if (!string.IsNullOrEmpty(_root))
            sources = sources.Concat(_files.Values.SelectMany(static files => files).Select(file => Path.Combine(_root, file))).Concat(Under(_root, "*.*axaml")).Concat(Under(_root, "*.xaml"));
        foreach (var file in sources)
        {
            if (!File.Exists(file)) continue;
            var text = File.ReadAllText(file);
            foreach (Match m in Word().Matches(text))
            {
                var w = m.Value;
                words.Add(w);
                var mapped = repoProfile.MapApiIdentToSource(w);
                if (mapped != w) words.Add(mapped);
            }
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

    /// <summary>Takes what the whole-projected files of a project declare: those types are written from whole sources, not synthesized.</summary>
    public void Declare(string project, RuntimeKernelIndex kernel)
    {
        var linked = new RuntimeKernelIndex();
        foreach (var file in _files.GetValueOrDefault(project, []))
        {
            var path = Path.Combine(_root, file);
            if (!File.Exists(path)) throw new FileNotFoundException($"{path} is missing. Check out the reference source directory or pass --source <dir>.");
            linked.Add(path, mapToSource: false, Symbols);
        }
        kernel.LinkedTypes.UnionWith(linked.DeclaredTypes);
        kernel.DeclaredTypes.UnionWith(linked.DeclaredTypes);
    }
}
