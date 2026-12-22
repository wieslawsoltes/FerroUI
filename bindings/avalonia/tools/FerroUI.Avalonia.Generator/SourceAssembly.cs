using System.Reflection.PortableExecutable;
using System.Text;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.CSharp.Syntax;
using Microsoft.CodeAnalysis.Emit;

namespace FerroUI.Avalonia.Generator;

/// <summary>
/// The official assemblies that are for one platform only, where they are not among the others: the source of such a package is compiled against the
/// assemblies that are there. The generator reads what comes of it as it reads an official one; nothing runs it.
/// </summary>
internal static class SourceAssembly
{
    /// <summary>The packages, with the folder of each and the files it has from elsewhere.</summary>
    private static readonly Dictionary<string, string[]> s_packages = new(StringComparer.Ordinal)
    {
        ["Avalonia.LinuxFramebuffer"] = ["Linux/Avalonia.LinuxFramebuffer", "Shared/RawEventGrouping.cs"],
        ["Avalonia.Browser"] = ["Browser/Avalonia.Browser", "Shared/RawEventGrouping.cs"],
    };

    /// <summary>Adds the packages that are not among <paramref name="assemblies"/>. One that does not compile stays away, with the reason.</summary>
    public static void AddMissing(Dictionary<string, string> assemblies, string source, byte[] publicKey)
    {
        if (!assemblies.ContainsKey("Avalonia.Base")) return;
        var references = new Lazy<List<MetadataReference>>(() => [.. Directory.GetFiles(Path.GetDirectoryName(typeof(object).Assembly.Location)!, "*.dll").Concat(assemblies.Values).Where(IsManaged).Select(static path => MetadataReference.CreateFromFile(path))]);
        foreach (var (name, places) in s_packages)
        {
            if (assemblies.ContainsKey(name)) continue;
            var files = places.SelectMany(place => FilesOf(Path.Combine(source, place))).ToList();
            if (files.Count > 0 && Compile(name, files, references.Value, publicKey) is { } path) assemblies[name] = path;
        }
    }

    private static IEnumerable<string> FilesOf(string place)
        => Directory.Exists(place) ? Directory.GetFiles(place, "*.cs", SearchOption.AllDirectories).Where(static file => !file.Replace('\\', '/').Contains("/obj/", StringComparison.Ordinal)).Order(StringComparer.Ordinal)
            : File.Exists(place) ? [place] : [];

    private static bool IsManaged(string path)
    {
        using var file = File.OpenRead(path);
        using var image = new PEReader(file);
        return image.HasMetadata;
    }

    private static string? Compile(string name, List<string> files, List<MetadataReference> references, byte[] publicKey)
    {
        var options = new CSharpParseOptions(LanguageVersion.Preview, preprocessorSymbols: LinkedSource.Symbols);
        var trees = files.Select(file => CSharpSyntaxTree.Create((CSharpSyntaxNode)new WithoutParts().Visit(CSharpSyntaxTree.ParseText(File.ReadAllText(file), options).GetRoot())!, options, file, Encoding.UTF8));
        // The key opens the internals of the other packages, as it does for the official one.
        var compilation = CSharpCompilation.Create(name, trees, references, new CSharpCompilationOptions(OutputKind.DynamicallyLinkedLibrary, optimizationLevel: OptimizationLevel.Release, allowUnsafe: true,
            cryptoPublicKey: [.. publicKey], deterministic: true, nullableContextOptions: NullableContextOptions.Enable));
        // Where a body needs what the build of the package adds, the declarations alone say enough.
        foreach (bool isDeclared in new[] { false, true })
        {
            using var made = new MemoryStream();
            var result = compilation.Emit(made, options: isDeclared ? new EmitOptions(metadataOnly: true) : null);
            if (!result.Success)
            {
                Console.WriteLine($"{name} does not compile{(isDeclared ? ", nor do its declarations" : "")}: {string.Join("; ", result.Diagnostics.Where(static one => one.Severity == DiagnosticSeverity.Error).Take(5))}");
                continue;
            }
            var path = Path.Combine(Directory.CreateDirectory(Path.Combine(Path.GetTempPath(), "ferroui-avalonia-generator")).FullName, name + ".dll");
            File.WriteAllBytes(path, made.ToArray());
            return path;
        }
        return null;
    }

    /// <summary>The compiler has another part of some methods written by a generator, as those of the page: without it such a method is one of a library.</summary>
    private sealed class WithoutParts : CSharpSyntaxRewriter
    {
        public override SyntaxNode? VisitMethodDeclaration(MethodDeclarationSyntax node)
            => node is { Body: null, ExpressionBody: null } && node.Modifiers.FirstOrDefault(static one => one.IsKind(SyntaxKind.PartialKeyword)) is var part && part.IsKind(SyntaxKind.PartialKeyword)
                ? node.WithModifiers(node.Modifiers.Replace(part, SyntaxFactory.Token(SyntaxKind.ExternKeyword).WithTriviaFrom(part))) : node;
    }
}
