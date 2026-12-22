using System.Text.Json;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.CSharp.Syntax;

namespace FerroUI.Avalonia.Generator;

/// <summary>
/// Classes of the original that exist in .NET only but for a few members (<c>originals.json</c>): each source is written as it is, as partial
/// classes, without the members a class has in <c>Runtime/</c>. A source without such members is linked instead (<see cref="LinkedSource"/>).
/// <list type="bullet">
/// <item><c>only</c>: by type the members taken, where FerroUI has the rest of the class; one of several with the types of its parameters.</item>
/// <item><c>without</c>: members or types that are left out, as the generator writes them another way.</item>
/// <item><c>named</c>: members that have another name here, so that one in <c>Runtime/</c> calls them.</item>
/// <item><c>branches</c>: by method the properties it hears here, where it tells by <c>if</c> which one changed: FerroUI does the rest.</item>
/// <item><c>omit</c>: methods nobody calls, as FerroUI does what they do.</item>
/// <item><c>replace</c>: texts of the source with what stands here in their place. Each is there exactly once, so that a source that changes is noticed.
/// With <c>…</c> in it, it is what the source has from the text before to the text after.</item>
/// </list>
/// Members the generator writes as they are, too, are left to it (<see cref="ShimEmitter.WrittenToo"/>).
/// </summary>
internal sealed class OriginalSource
{
    private sealed record Entry(Dictionary<string, string>? Only, string[]? Without, Dictionary<string, string>? Named, Dictionary<string, string>? Replace, Dictionary<string, string>? Branches, string[]? Omit);

    private readonly Dictionary<string, Dictionary<string, Entry>> _projects;
    private readonly string _root;
    private readonly HashSet<string> _names = new(StringComparer.Ordinal);

    public OriginalSource(string list, string root)
    {
        _root = root;
        using var document = JsonDocument.Parse(File.ReadAllText(list));
        var options = new JsonSerializerOptions { PropertyNameCaseInsensitive = true };
        _projects = document.RootElement.EnumerateObject().Where(static p => p.Value.ValueKind == JsonValueKind.Object)
            .ToDictionary(static p => p.Name, p => p.Value.Deserialize<Dictionary<string, Entry>>(options)!);
    }

    /// <summary>All files members are taken from.</summary>
    public IEnumerable<string> Files => _projects.Values.SelectMany(static files => files.Keys);

    /// <summary>The sources of a project, which <paramref name="kernel"/> has from then on.</summary>
    /// <param name="plain">The members the generator writes as they are (<see cref="ShimEmitter.WrittenToo"/>): they are left to it.</param>
    public List<(string Name, string Code)> Write(string project, RuntimeKernelIndex kernel, IEnumerable<Type> types, IReadOnlyDictionary<string, string>? plain = null)
    {
        foreach (var type in types.Select(static type => type.FullName!).Concat(kernel.DeclaredTypes)) _names.UnionWith([type, type.LastIndexOf('.') is > 0 and var end ? type[..end] : type]);
        var written = new List<(string, string)>();
        var units = new List<CompilationUnitSyntax>();
        foreach (var (file, entry) in _projects.GetValueOrDefault(project, []))
        {
            var text = File.ReadAllText(Path.Combine(_root, file));
            foreach (var (from, to) in entry.Replace ?? [])
            {
                var ends = from.Split('…');
                int start = text.IndexOf(ends[0], StringComparison.Ordinal), end = start < 0 ? -1 : text.IndexOf(ends[^1], start, StringComparison.Ordinal);
                if (end < 0 || text.IndexOf(ends[0], start + 1, StringComparison.Ordinal) >= 0) throw new InvalidDataException($"originals.json: {file} does not have \"{from}\" once");
                text = text[..start] + to + text[(end + ends[^1].Length)..];
            }
            var unit = CSharpSyntaxTree.ParseText(text, new CSharpParseOptions(preprocessorSymbols: LinkedSource.Symbols)).GetCompilationUnitRoot();
            var taken = new Taken(entry, kernel) { Plain = plain, Untouched = entry.Replace is null ? null : File.ReadAllText(Path.Combine(_root, file)) };
            unit = (CompilationUnitSyntax)taken.Visit(unit);
            foreach (var name in taken.Missing()) throw new InvalidDataException($"originals.json: {file} has no {name}");
            // Namespaces of the original that this package has nothing of.
            unit = unit.WithUsings(SyntaxFactory.List(unit.Usings.Where(use => use.Name?.ToString() is not { } name || !name.StartsWith("Avalonia.", StringComparison.Ordinal) || _names.Contains(name))));
            unit = unit.WithMembers(SyntaxFactory.List(unit.Members.Where(static of => of is not BaseNamespaceDeclarationSyntax { Members.Count: 0 })));
            if (unit.Members.Count == 0) { if (plain != null) Console.WriteLine($"originals.json: nothing of {file} is taken any more"); continue; }
            unit = unit.NormalizeWhitespace(eol: "\n");
            units.Add(unit);
            written.Add((Path.GetFileNameWithoutExtension(file).Trim() + ".g.cs", $"// <auto-generated>{Path.GetFileName(file)} of the original, without what this package has of its own (originals.json)</auto-generated>\n#nullable enable\n#pragma warning disable\n{unit.ToFullString()}\n"));
        }
        foreach (var unit in units) kernel.Add(unit);
        return written;
    }

    private sealed class Taken(Entry entry, RuntimeKernelIndex kernel) : CSharpSyntaxRewriter
    {
        private readonly HashSet<string> _found = new(StringComparer.Ordinal);
        private readonly string[]? _only = entry.Only?.SelectMany(static of => of.Value.Split(' ').Select(member => $"{of.Key}.{member}")).ToArray();

        public IReadOnlyDictionary<string, string>? Plain { get; init; }
        /// <summary>The source before <c>replace</c>: a member that is another one here is taken.</summary>
        public string? Untouched { get; init; }

        /// <summary>Whether the generator may write a member that says nothing more than the API: one with a value of its own, or with an instruction for the compiler, is taken.</summary>
        private bool IsLeft(MemberDeclarationSyntax member, TypeDeclarationSyntax of, string key)
            => Plain?.GetValueOrDefault(key) is { } written && InheritedBy(member.Modifiers.Select(static word => word.Text)).SequenceEqual(InheritedBy(written.Split('(', '{')[0].Split(' '))) && Untouched?.Contains(member.ToString(), StringComparison.Ordinal) != false && !member.AttributeLists.SelectMany(static list => list.Attributes).Any(static one => one.Name.ToString() is "MethodImpl") && member switch
            {
                PropertyDeclarationSyntax { Initializer: null, AccessorList: var accessors } p => p.ExpressionBody != null || accessors!.Accessors.Any(static one => one.Body != null || one.ExpressionBody != null) == !Plain[key].Contains("get;", StringComparison.Ordinal),
                PropertyDeclarationSyntax => false,
                // The values the fields begin with are said there.
                ConstructorDeclarationSyntax { Initializer.ThisOrBaseKeyword.RawKind: (int)SyntaxKind.ThisKeyword } => true,
                ConstructorDeclarationSyntax => !BeginsWithValues(of),
                _ => true,
            };

        /// <summary>Whether a constructor gives something a value before its body.</summary>
        private static bool BeginsWithValues(TypeDeclarationSyntax of)
            => of.Members.Any(static one => !one.Modifiers.Any(SyntaxKind.StaticKeyword) && !one.Modifiers.Any(SyntaxKind.ConstKeyword)
                && (one is PropertyDeclarationSyntax { Initializer: not null } || one is FieldDeclarationSyntax { Declaration.Variables: var all } && all.Any(static v => v.Initializer != null)));

        /// <summary>The words that say what a derived class has to do with a member.</summary>
        private static IEnumerable<string> InheritedBy(IEnumerable<string> words) => words.Where(static word => word is "abstract" or "override" or "sealed" or "virtual").Order();

        /// <summary>The properties the method that is visited hears, as <c>branches</c> has them.</summary>
        private string[]? _heard;

        public IEnumerable<string> Missing() => (_only ?? []).Concat(entry.Without ?? []).Concat(entry.Named?.Keys ?? Enumerable.Empty<string>()).Concat(entry.Omit ?? [])
            .Concat(entry.Branches?.SelectMany(static of => of.Value.Split(' ').Select(property => $"{of.Key}.{property}")) ?? []).Where(name => !_found.Contains(name));

        // Comments and directives stay with the original.
        public override SyntaxTrivia VisitTrivia(SyntaxTrivia trivia) => trivia.IsKind(SyntaxKind.WhitespaceTrivia) || trivia.IsKind(SyntaxKind.EndOfLineTrivia) ? trivia : default;

        public override SyntaxNode? VisitClassDeclaration(ClassDeclarationSyntax node) => Type(node, (TypeDeclarationSyntax)base.VisitClassDeclaration(node)!);
        public override SyntaxNode? VisitStructDeclaration(StructDeclarationSyntax node) => Type(node, (TypeDeclarationSyntax)base.VisitStructDeclaration(node)!);
        public override SyntaxNode? VisitRecordDeclaration(RecordDeclarationSyntax node) => Type(node, (TypeDeclarationSyntax)base.VisitRecordDeclaration(node)!);
        public override SyntaxNode? VisitInterfaceDeclaration(InterfaceDeclarationSyntax node) => Type(node, (TypeDeclarationSyntax)base.VisitInterfaceDeclaration(node)!);

        // An enum or a delegate applications see is the generator's.
        public override SyntaxNode? VisitEnumDeclaration(EnumDeclarationSyntax node) => IsGenerated(node, node.Identifier.Text) ? null : base.VisitEnumDeclaration(node);
        public override SyntaxNode? VisitDelegateDeclaration(DelegateDeclarationSyntax node) => IsGenerated(node, node.Identifier.Text) ? null : base.VisitDelegateDeclaration(node);

        private bool IsGenerated(MemberDeclarationSyntax node, string name)
            => node.Parent is not TypeDeclarationSyntax && (Says(entry.Without, name) || node.Modifiers.Any(SyntaxKind.PublicKeyword));

        public override SyntaxNode? VisitMethodDeclaration(MethodDeclarationSyntax node)
        {
            var name = $"{(node.Parent as TypeDeclarationSyntax)?.Identifier.Text}.{Declared(node)}";
            _heard = entry.Branches?.GetValueOrDefault(name)?.Split(' ');
            var method = base.VisitMethodDeclaration(node);
            foreach (var property in _heard ?? []) if (node.DescendantNodes().OfType<IfStatementSyntax>().Any(one => Hears(one, property))) _found.Add($"{name}.{property}");
            _heard = null;
            return method;
        }

        private static bool Hears(IfStatementSyntax branch, string? property = null)
            => branch.Condition.DescendantNodesAndSelf().OfType<BinaryExpressionSyntax>().Any(one => one.IsKind(SyntaxKind.EqualsExpression) && one.Left is MemberAccessExpressionSyntax { Name.Identifier.Text: "Property" }
                && (property is null || one.Right.ToString() == property));

        /// <summary>A branch for a property FerroUI alone hears goes, and the next one has its place.</summary>
        public override SyntaxNode? VisitIfStatement(IfStatementSyntax node)
        {
            if (_heard is null || !Hears(node) || _heard.Any(property => Hears(node, property))) return base.VisitIfStatement(node);
            return node.Else is { } other ? Visit(other.Statement) : node.Parent is ElseClauseSyntax ? SyntaxFactory.Block() : null;
        }

        public override SyntaxNode? VisitExpressionStatement(ExpressionStatementSyntax node)
        {
            var called = (node.Expression as InvocationExpressionSyntax)?.Expression.ToString();
            if (called is null || !Says(entry.Omit, called)) return base.VisitExpressionStatement(node);
            return node.Parent is BlockSyntax ? null : SyntaxFactory.Block();
        }

        private static string Named(TypeDeclarationSyntax type) => type.TypeParameterList?.Parameters.Count is { } arity ? $"{type.Identifier.Text}`{arity}" : type.Identifier.Text;

        private static string Full(TypeDeclarationSyntax type) => type.Parent switch
        {
            TypeDeclarationSyntax outer => $"{Full(outer)}+{Named(type)}",
            BaseNamespaceDeclarationSyntax space => $"{space.Name}.{Named(type)}",
            _ => Named(type),
        };

        private bool Says(string[]? names, string name) => names != null && Array.IndexOf(names, name) >= 0 && (_found.Add(name) || true);

        private SyntaxNode? Type(TypeDeclarationSyntax original, TypeDeclarationSyntax type)
        {
            var (full, name) = (Full(original), original.Identifier.Text);
            if (Says(entry.Without, name)) return null;
            bool isWhole = original.Parent is TypeDeclarationSyntax && !kernel.DeclaredTypes.Contains(full);
            var members = new List<MemberDeclarationSyntax>();
            // The members of the rewritten type come in the order of the original.
            var given = original.Members.Where(m => m is not BaseTypeDeclarationSyntax || type.Members.Any(t => t is BaseTypeDeclarationSyntax && Declared(t) == Declared(m))).ToArray();
            for (int i = 0; i < given.Length; i++)
            {
                var member = type.Members[i];
                var says = $"{name}.{Declared(given[i])}";
                // Overloads: with the types of their parameters.
                var exactly = given[i] is BaseMethodDeclarationSyntax { ParameterList: var list } ? $"{says}({string.Join(", ", list.Parameters.Select(static p => p.Type))})" : says;
                if (entry.Named != null && (entry.Named.TryGetValue(exactly, out var other) || entry.Named.TryGetValue(says, out other)) && member is MethodDeclarationSyntax method)
                {
                    _found.Add(entry.Named.ContainsKey(exactly) ? exactly : says);
                    members.Add(method.WithIdentifier(SyntaxFactory.Identifier(other)).WithModifiers(Private(method.Modifiers)));
                    continue;
                }
                if (!isWhole && (Says(entry.Without, says) || Says(entry.Without, exactly) || _only != null && !Says(_only, says) && !Says(_only, exactly.Replace(", ", ",").Replace(" ", "")))
                    || RuntimeKernelIndex.Keys(given[i], full).FirstOrDefault() is { } key && kernel.ExplicitMembers.Contains(key)) continue;
                if (!isWhole && RuntimeKernelIndex.Keys(given[i], full).FirstOrDefault() is { } own && IsLeft(given[i], original, own)) { kernel.LeftMembers.Add(own); continue; }
                if (given[i] is BaseTypeDeclarationSyntax inner and not TypeDeclarationSyntax && kernel.DeclaredTypes.Contains($"{full}+{inner.Identifier.Text}")) continue;
                members.Add(member);
                // A type that is taken with the type around it.
                if (given[i] is TypeDeclarationSyntax taken && !kernel.DeclaredTypes.Contains(Full(taken))) kernel.LinkedTypes.Add(Full(taken));
            }
            if (members.Count == 0 && (_only != null || kernel.LeftMembers.Any(name => name.StartsWith(full + "::", StringComparison.Ordinal)))) return null;
            // The compiler writes the constructor of a class that has none.
            if (_only == null && original.ParameterList == null && BeginsWithValues(original) && !original.Members.Any(static one => one is ConstructorDeclarationSyntax made && !made.Modifiers.Any(SyntaxKind.StaticKeyword))) kernel.TypesWithCtorParamCounts.Add($"{full}::0");
            // Attributes of a class come with the rest of it, and what it is derived from where only some members are taken.
            type = type.WithMembers(SyntaxFactory.List(members)).WithAttributeLists(isWhole ? type.AttributeLists : default);
            if (!isWhole && _only != null)
            {
                // The interfaces stay whose members are among them.
                var said = members.Select(static member => member switch
                {
                    MethodDeclarationSyntax method => Of(method.ExplicitInterfaceSpecifier),
                    BasePropertyDeclarationSyntax property => Of(property.ExplicitInterfaceSpecifier),
                    _ => "",
                }).ToHashSet();
                var kept = type.BaseList?.Types.Where(one => said.Contains($"{one.Type.ToString().Replace(" ", "")}.")).ToArray() ?? [];
                type = type.WithBaseList(kept.Length == 0 ? null : SyntaxFactory.BaseList(SyntaxFactory.SeparatedList(kept)).NormalizeWhitespace());
                if (type is RecordDeclarationSyntax record)
                    type = (TypeDeclarationSyntax)SyntaxFactory.ParseMemberDeclaration($"{record.Modifiers} {(record.ClassOrStructKeyword.IsKind(SyntaxKind.StructKeyword) ? "struct" : "class")} {record.Identifier}{record.TypeParameterList} {{ }}")!.NormalizeWhitespace() is var plain ? ((TypeDeclarationSyntax)plain).WithMembers(record.Members) : type;
            }
            return isWhole || type.Modifiers.Any(SyntaxKind.PartialKeyword) ? type : type.AddModifiers(SyntaxFactory.Token(SyntaxKind.PartialKeyword));
        }

        private static SyntaxTokenList Private(SyntaxTokenList modifiers)
            => new([SyntaxFactory.Token(SyntaxKind.PrivateKeyword), .. modifiers.Where(static m => m.Kind() is SyntaxKind.StaticKeyword or SyntaxKind.AsyncKeyword or SyntaxKind.UnsafeKeyword)]);

        private static string Of(ExplicitInterfaceSpecifierSyntax? specifier) => specifier is null ? "" : specifier.Name.ToString().Replace(" ", "") + ".";

        private static string Declared(MemberDeclarationSyntax member) => member switch
        {
            BaseTypeDeclarationSyntax type => type.Identifier.Text,
            MethodDeclarationSyntax method => Of(method.ExplicitInterfaceSpecifier) + method.Identifier.Text,
            PropertyDeclarationSyntax property => Of(property.ExplicitInterfaceSpecifier) + property.Identifier.Text,
            EventDeclarationSyntax one => Of(one.ExplicitInterfaceSpecifier) + one.Identifier.Text,
            BaseFieldDeclarationSyntax field => field.Declaration.Variables[0].Identifier.Text,
            ConstructorDeclarationSyntax made => made.Modifiers.Any(SyntaxKind.StaticKeyword) ? "static" : "new",
            DelegateDeclarationSyntax calls => calls.Identifier.Text,
            IndexerDeclarationSyntax item => Of(item.ExplicitInterfaceSpecifier) + "this",
            OperatorDeclarationSyntax sign => "operator" + sign.OperatorToken.Text,
            ConversionOperatorDeclarationSyntax => "operator",
            _ => "",
        };
    }
}
