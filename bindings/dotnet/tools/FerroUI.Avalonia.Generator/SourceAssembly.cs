using System.Reflection.PortableExecutable;
using System.Text;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.CSharp.Syntax;

namespace FerroUI.Avalonia.Generator;

/// <summary>
/// The official assemblies that are for one platform only, where they are not among the others: the source of such a package is compiled against the
/// assemblies that are there. The generator reads what comes of it as it reads an official one; nothing runs it.
/// </summary>
/// <remarks>
/// The build of some of them writes code from descriptions of interfaces (D-Bus, COM, Wayland) that is not in the source. What needs that code is never
/// public: such a member goes, and the body of a method that needs it goes. What the package shows is as in the official one, or it is not made.
/// </remarks>
internal static class SourceAssembly
{
    /// <summary>The packages, one after those it needs, with the folder of each and the files it has from elsewhere.</summary>
    private static readonly (string Name, string[] Places)[] s_packages =
    [
        ("Avalonia.FreeDesktop", ["Avalonia.FreeDesktop"]),
        ("Avalonia.FreeDesktop.AtSpi", ["Avalonia.FreeDesktop.AtSpi"]),
        ("Avalonia.X11", ["Avalonia.X11", "Shared/RawEventGrouping.cs"]),
        ("Avalonia.Wayland", ["Avalonia.Wayland", "Shared/RawEventGrouping.cs", "Avalonia.X11/X11IconLoader.cs", "Avalonia.X11/Selections/UriListHelper.cs", "Avalonia.X11/Interop/Glib.cs", "Avalonia.X11/Dispatching/GlibDispatcherImplBase.cs"]),
        ("Avalonia.Win32.Automation", ["Windows/Avalonia.Win32.Automation"]),
        ("Avalonia.Win32", ["Windows/Avalonia.Win32"]),
        ("Avalonia.Native", ["Avalonia.Native"]),
        ("Avalonia.Desktop", ["Avalonia.Desktop"]),
        ("Avalonia.LinuxFramebuffer", ["Linux/Avalonia.LinuxFramebuffer", "Shared/RawEventGrouping.cs"]),
        ("Avalonia.Browser", ["Browser/Avalonia.Browser", "Shared/RawEventGrouping.cs"]),
    ];

    /// <summary>Adds the packages that are not among <paramref name="assemblies"/>. One that cannot be made stays away, with the reason.</summary>
    public static void AddMissing(Dictionary<string, string> assemblies, string source, byte[] publicKey)
    {
        if (!assemblies.ContainsKey("Avalonia.Base")) return;
        var references = new Lazy<List<MetadataReference>>(() => [.. Directory.GetFiles(Path.GetDirectoryName(typeof(object).Assembly.Location)!, "*.dll").Concat(assemblies.Values).Where(IsManaged).Select(static path => MetadataReference.CreateFromFile(path))]);
        foreach (var (name, places) in s_packages)
        {
            if (assemblies.ContainsKey(name)) continue;
            var files = places.SelectMany(place => FilesOf(Path.Combine(source, place))).ToList();
            if (files.Count == 0 || Compile(name, files, references.Value, publicKey) is not { } path) continue;
            assemblies[name] = path;
            references.Value.Add(MetadataReference.CreateFromFile(path));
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
        SyntaxTree Tree(SyntaxNode root, string file) => CSharpSyntaxTree.Create((CSharpSyntaxNode)root, options, file, Encoding.UTF8);
        // The key opens the internals of the other packages, as it does for the official one.
        var compilation = CSharpCompilation.Create(name, files.Select(file => Tree(new WithoutParts().Visit(CSharpSyntaxTree.ParseText(File.ReadAllText(file), options).GetRoot())!, file)), references,
            new CSharpCompilationOptions(OutputKind.DynamicallyLinkedLibrary, optimizationLevel: OptimizationLevel.Release, allowUnsafe: true, cryptoPublicKey: [.. publicKey], deterministic: true, nullableContextOptions: NullableContextOptions.Enable));
        var emptied = new SortedSet<string>(StringComparer.Ordinal);
        // Each round leaves out something, which may be what others need.
        for (int round = 0; ; round++)
        {
            using var made = new MemoryStream();
            var errors = compilation.Emit(made).Diagnostics.Where(static one => one.Severity == DiagnosticSeverity.Error).ToList();
            if (errors.Count == 0)
            {
                Console.WriteLine($"{name} is read from its source{(emptied.Count == 0 ? "" : $", without what these do: {string.Join(", ", emptied)}")}");
                var path = Path.Combine(Directory.CreateDirectory(Path.Combine(Path.GetTempPath(), "ferroui-avalonia-generator")).FullName, name + ".dll");
                File.WriteAllBytes(path, made.ToArray());
                return path;
            }
            var needed = new List<Diagnostic>();
            var next = compilation;
            foreach (var group in errors.GroupBy(static one => one.Location.SourceTree))
            {
                if (group.Key is not { } tree) { needed.AddRange(group); continue; }
                var (model, root) = (compilation.GetSemanticModel(tree), tree.GetRoot());
                var (gone, less) = (new HashSet<SyntaxNode>(), new HashSet<SyntaxNode>());
                foreach (var error in group)
                    if (!Leave(root.FindNode(error.Location.SourceSpan, getInnermostNodeForTie: true), model, gone, less, emptied)) needed.Add(error);
                var mark = new SyntaxAnnotation();
                root = root.ReplaceNodes(gone.Concat(less), (old, now) => gone.Contains(old) ? now.WithAdditionalAnnotations(mark) : Emptied(now));
                next = next.ReplaceSyntaxTree(tree, Tree(root.RemoveNodes(root.GetAnnotatedNodes(mark), SyntaxRemoveOptions.KeepNoTrivia)!, tree.FilePath));
            }
            if (needed.Count > 0 || round > 50)
            {
                Console.WriteLine($"{name} does not compile: {string.Join("; ", (needed.Count > 0 ? needed : errors).Take(5))}");
                return null;
            }
            compilation = next;
        }
    }

    /// <summary>Finds what an error leaves out: the body it is in, or else what declares it where nobody outside sees that. False where the package would show less.</summary>
    private static bool Leave(SyntaxNode at, SemanticModel model, HashSet<SyntaxNode> gone, HashSet<SyntaxNode> less, SortedSet<string> emptied)
    {
        foreach (var node in at.AncestorsAndSelf())
        {
            if (BodyOf(node) is { } body && body.Span.Contains(at.Span))
            {
                less.Add(node);
                var owner = node.FirstAncestorOrSelf<MemberDeclarationSyntax>()!;
                if (IsVisible(SymbolOf(owner, model))) emptied.Add(SymbolOf(owner, model)!.ToDisplayString());
                return true;
            }
            switch (node)
            {
                case UsingDirectiveSyntax: gone.Add(node); return true;
                case AttributeSyntax { Parent: AttributeListSyntax { Attributes.Count: 1 } list }: gone.Add(list); return !IsVisible(SymbolOf(list.Parent!, model));
                case AttributeSyntax: gone.Add(node); return !IsVisible(SymbolOf(node.Parent!.Parent!, model));
                case BaseTypeSyntax { Parent: BaseListSyntax bases }: gone.Add(bases.Types.Count == 1 ? bases : node); return !IsVisible(SymbolOf(bases.Parent!, model));
                case MemberDeclarationSyntax and not (BaseNamespaceDeclarationSyntax or EnumMemberDeclarationSyntax): gone.Add(node); return !IsVisible(SymbolOf(node, model));
            }
        }
        return false;
    }

    /// <summary>What a member does, or the value it begins with.</summary>
    private static SyntaxNode? BodyOf(SyntaxNode node) => node switch
    {
        BaseMethodDeclarationSyntax method => method.Body ?? (SyntaxNode?)method.ExpressionBody,
        AccessorDeclarationSyntax accessor => accessor.Body ?? (SyntaxNode?)accessor.ExpressionBody,
        PropertyDeclarationSyntax property => property.ExpressionBody ?? (SyntaxNode?)property.Initializer,
        IndexerDeclarationSyntax indexer => indexer.ExpressionBody,
        VariableDeclaratorSyntax { Parent.Parent: BaseFieldDeclarationSyntax } field => field.Initializer,
        _ => null,
    };

    private static SyntaxNode Emptied(SyntaxNode node)
    {
        var nothing = SyntaxFactory.ThrowExpression(SyntaxFactory.LiteralExpression(SyntaxKind.NullLiteralExpression));
        var block = SyntaxFactory.Block(SyntaxFactory.ThrowStatement(nothing.Expression));
        return node switch
        {
            BaseMethodDeclarationSyntax method => method.WithExpressionBody(null).WithBody(block).WithSemicolonToken(default),
            AccessorDeclarationSyntax accessor => accessor.WithExpressionBody(null).WithBody(block).WithSemicolonToken(default),
            PropertyDeclarationSyntax { ExpressionBody: { } body } property => property.WithExpressionBody(body.WithExpression(nothing)),
            PropertyDeclarationSyntax property => property.WithInitializer(null).WithSemicolonToken(default),
            IndexerDeclarationSyntax { ExpressionBody: { } body } indexer => indexer.WithExpressionBody(body.WithExpression(nothing)),
            VariableDeclaratorSyntax field => field.WithInitializer(null),
            _ => node,
        };
    }

    private static ISymbol? SymbolOf(SyntaxNode node, SemanticModel model)
        => node is BaseFieldDeclarationSyntax { Declaration.Variables: [var first, ..] } ? model.GetDeclaredSymbol(first)
            : node.FirstAncestorOrSelf<MemberDeclarationSyntax>() is { } member ? model.GetDeclaredSymbol(member) : null;

    /// <summary>Whether another package can see it.</summary>
    private static bool IsVisible(ISymbol? symbol)
    {
        if (symbol is null) return false;
        for (var at = symbol; at is not (null or INamespaceSymbol); at = at.ContainingSymbol)
            if (at.DeclaredAccessibility is not (Accessibility.Public or Accessibility.Protected or Accessibility.ProtectedOrInternal)) return false;
        return true;
    }

    /// <summary>The compiler has another part of some methods written by a generator, as those of the page: without it such a method is one of a library.</summary>
    private sealed class WithoutParts : CSharpSyntaxRewriter
    {
        public override SyntaxNode? VisitMethodDeclaration(MethodDeclarationSyntax node)
            => node is { Body: null, ExpressionBody: null } && node.Modifiers.FirstOrDefault(static one => one.IsKind(SyntaxKind.PartialKeyword)) is var part && part.IsKind(SyntaxKind.PartialKeyword)
                ? node.WithModifiers(node.Modifiers.Replace(part, SyntaxFactory.Token(SyntaxKind.ExternKeyword).WithTriviaFrom(part))) : node;
    }
}
