using System.Xml.Linq;

namespace FerroUI.Avalonia.Generator;

/// <summary>The upstream files that the projects compile unchanged: <c>links.props</c>, which the projects import too.</summary>
internal sealed class LinkedSource
{
    private static readonly string[] Symbols = ["NET", "AVALONIA_REMOTE_PROTOCOL", .. Enumerable.Range(5, 7).Select(static version => $"NET{version}_0_OR_GREATER")];

    private readonly Dictionary<string, string[]> _files;
    private readonly string _root;

    private LinkedSource(Dictionary<string, string[]> files, string root) => (_files, _root) = (files, root);

    public static LinkedSource Load(string list, string root)
        => new(XDocument.Load(list).Root!.Elements("ItemGroup").ToDictionary(
            static group => group.Attribute("Condition")!.Value.Split('\'')[3],
            static group => group.Elements("Linked").Select(static link => link.Attribute("Include")!.Value).ToArray()), root);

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
        if (linked.DeclaredTypes.FirstOrDefault(kernel.DeclaredTypes.Contains) is { } twice) throw new InvalidOperationException($"{twice} of {project} is written by hand and in a linked file.");
        kernel.LinkedTypes.UnionWith(linked.DeclaredTypes);
        kernel.DeclaredTypes.UnionWith(linked.DeclaredTypes);
    }
}
