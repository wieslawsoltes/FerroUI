using System.Text.RegularExpressions;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.CSharp.Syntax;

namespace FerroUI.Avalonia.Generator;

/// <summary>
/// The files of <c>links.props</c> that are not compiled as they are: the generator writes every member of which it knows what it does, and takes
/// the others from the source, with the private members they use. What nobody names is not there. The members taken are found by writing the
/// packages until nothing is missing.
/// <list type="bullet">
/// <item>A field is state: who takes it takes all members that use it, so that one side has the whole state.</item>
/// <item>A constructor that is taken takes the values properties and fields begin with.</item>
/// <item>A type is its source's where a part has no meaning: a constructor in its head, a source generator that reads its members, a class of the
/// property system, or something missing that its source does not say by name. The generator writes nothing of it; what nobody reaches is left out.</item>
/// <item>The files of <c>originals.json</c> are given (<see cref="OriginalSource"/>): the generator completes their types, and what nobody reaches is
/// left out as well.</item>
/// </list>
/// </summary>
internal sealed partial class NeededSource
{
    private sealed class Declared(string key, Declared? outer)
    {
        public readonly string Key = key;
        public readonly Declared? Outer = outer;
        public readonly List<TypeDeclarationSyntax> Parts = [];
        public readonly List<Declared> Nested = [];
        public bool IsWhole, HasOnlyImplicitConstructor;
        /// <summary>Whether all of the source stays.</summary>
        public bool IsEntire;
        /// <summary>Whether the type comes from <c>originals.json</c> only.</summary>
        public bool IsGiven;
        /// <summary>Whether a part is written by hand, which may name what is private.</summary>
        public bool IsShared;
        /// <summary>Whether the generator writes a record as a class or a structure with the members of one.</summary>
        public bool IsPlain;
        /// <summary>Whether the source has the type for itself, so that the generator writes none of what it is.</summary>
        public bool IsNamed;
        /// <summary>Whether the generator only adds members to the type: what it is its source says.</summary>
        public bool IsPart => IsHidden || IsNamed || IsWhole && !IsGiven && !IsCompleted || Outer is { IsPart: true };
        /// <summary>Whether the generator completes the type: all around it is its source's too.</summary>
        public bool IsCompleted => IsWhole && !IsEntire && (Outer is null || Outer.IsCompleted);
        public string Name => Parts[0].Identifier.Text;
        public IEnumerable<MemberDeclarationSyntax> Members => Parts.SelectMany(static part => part.Members);
        public bool IsPublic => Parts.Any(static part => part.Modifiers.Any(SyntaxKind.PublicKeyword) || part.Modifiers.Any(SyntaxKind.ProtectedKeyword)) && (Outer is null || Outer.IsPublic);
        /// <summary>Whether nobody but the type around it sees it.</summary>
        public bool IsHidden => Outer != null && (Outer.IsHidden || Parts[0].Parent is not InterfaceDeclarationSyntax && !Parts.Any(static part => part.Modifiers.Any(static one => one.Kind() is SyntaxKind.PublicKeyword or SyntaxKind.InternalKeyword or SyntaxKind.ProtectedKeyword)));
        public IEnumerable<Declared> All => Nested.SelectMany(static one => one.All).Prepend(this);
    }

    private sealed record Source(string File, CompilationUnitSyntax Unit, bool IsGiven)
    {
        /// <summary>The texts of the members of a source that is changed here, before that.</summary>
        public HashSet<string>? Untouched { get; init; }
    }

    private readonly Dictionary<string, List<Source>> _sources = new(StringComparer.Ordinal);
    private readonly Dictionary<string, Dictionary<string, Declared>> _types = new(StringComparer.Ordinal);
    private readonly Dictionary<SyntaxNode, Declared> _typeOf = [];
    private readonly HashSet<SyntaxNode> _taken = [];
    /// <summary>The fields of values that the generator writes.</summary>
    private readonly HashSet<SyntaxNode> _written = [];
    /// <summary>Members of the sources that the generator writes too: they are left to it.</summary>
    private readonly HashSet<MemberDeclarationSyntax> _left = [];
    private readonly HashSet<SyntaxNode> _asked = [];
    /// <summary>The members the generator was told of: when it misses one of them still, it does not know it by its declaration.</summary>
    private readonly HashSet<SyntaxNode> _given = [];
    private readonly Dictionary<SyntaxNode, HashSet<string>> _words = [];
    /// <summary>The enumerations and delegates of the sources.</summary>
    private readonly HashSet<string> _names = new(StringComparer.Ordinal);
    private readonly Queue<(Declared Type, MemberDeclarationSyntax Member)> _open = [];
    private readonly string _root;
    private readonly SortedDictionary<string, string> _why = new(StringComparer.Ordinal);

    /// <summary>What the sources that are compiled name: grows with what is taken.</summary>
    public HashSet<string> Words { get; }

    /// <summary>What the namespaces have, for those a source still uses with what is taken of it.</summary>
    public NamespaceNames? Namespaces { get; set; }

    /// <summary>Whether something was taken since this was set to false.</summary>
    public bool IsChanged { get; set; }

    public NeededSource(IEnumerable<(string Project, string File)> files, string root, HashSet<string> words)
    {
        (Words, _root) = (words, root);
        foreach (var (project, file) in files)
        {
            var unit = CSharpSyntaxTree.ParseText(File.ReadAllText(Path.Combine(root, file)), new CSharpParseOptions(preprocessorSymbols: LinkedSource.Symbols)).GetCompilationUnitRoot();
            if (unit.GetDiagnostics().FirstOrDefault(static one => one.Severity == DiagnosticSeverity.Error) is { } error) throw new InvalidDataException($"{file} belongs in whole.props, as the generator cannot read it: {error.GetMessage()}");
            Add(project, new(file, unit, false));
        }
        foreach (var types in _types.Values)
            foreach (var type in types.Values)
                if (type.Parts.Any(IsReadByGenerators)) MarkWhole(type, "a source generator reads its members");
        Close();
    }

    private void Add(string project, Source source)
    {
        if (!_sources.TryGetValue(project, out var sources)) (_sources[project], _types[project]) = (sources = [], new(StringComparer.Ordinal));
        sources.Add(source);
        foreach (var type in source.Unit.DescendantNodes().OfType<TypeDeclarationSyntax>()) Find(project, type);
        foreach (var node in source.Unit.DescendantNodes().OfType<MemberDeclarationSyntax>())
            if (node is EnumDeclarationSyntax or DelegateDeclarationSyntax)
            {
                _names.UnionWith(NamesOf(node));
                if (source.IsGiven && node.Parent is not TypeDeclarationSyntax) _taken.Add(node);
            }
    }

    /// <summary>Adds the sources of a project of which <c>originals.json</c> says what is taken.</summary>
    /// <param name="kernel">What is written by hand.</param>
    public void Give(string project, IReadOnlyCollection<(string File, CompilationUnitSyntax Unit, HashSet<string>? Untouched)> sources, RuntimeKernelIndex kernel)
    {
        var known = _types.GetValueOrDefault(project, []).Keys.ToHashSet(StringComparer.Ordinal);
        foreach (var (file, unit, untouched) in sources) Add(project, new(file, unit, true) { Untouched = untouched });
        var given = sources.Select(static source => source.Unit.SyntaxTree).ToHashSet();
        foreach (var type in _types.GetValueOrDefault(project, []).Values.ToArray())
        {
            type.IsShared = kernel.DeclaredTypes.Contains(type.Key);
            if (!type.Parts.Any(part => given.Contains(part.SyntaxTree))) continue;
            // A type both lists have is all in the sources.
            type.IsGiven = !known.Contains(type.Key);
            type.IsNamed = kernel.LinkedTypes.Contains(type.Key);
            if (type.Outer is null) MarkWhole(type, "originals.json");
        }
        foreach (var (file, unit, _) in sources)
        {
            if (!file.EndsWith(".xaml.cs", StringComparison.Ordinal)) continue;
            // The document of a class names its handlers, which are private.
            var named = new HashSet<string>(StringComparer.Ordinal);
            LinkedSource.Add(named, File.ReadAllText(Path.Combine(_root, file[..^3])));
            foreach (var part in unit.DescendantNodes().OfType<TypeDeclarationSyntax>()) Use(_typeOf[part], named);
        }
        Close();
    }

    /// <summary>By file the lines taken and what they are for, the most first.</summary>
    public IEnumerable<string> Report()
        => _sources.SelectMany(of => of.Value.Select(source => (of.Key, source.File, Code: Text(source) is { } code ? code.Count(static c => c == '\n') : 0, Why: string.Join("; ", _types[of.Key].Values
                .Where(type => type.Parts.Any(part => part.SyntaxTree == source.Unit.SyntaxTree)).SelectMany(type => _why.Where(why => why.Key.StartsWith(type.Key + "\t", StringComparison.Ordinal)).Select(static why => why.Key.Replace('\t', '.') + why.Value))))))
            .OrderByDescending(static line => line.Code).Select(static line => $"{line.Code}\t{line.Key}\t{line.File}\t{line.Why}");

    /// <summary>The members taken with their lines: whose they are, the reason their type is not written, the head and the text without what is in it.</summary>
    public IEnumerable<string> Members()
        => from of in _types from type in of.Value.Values from member in type.Members
           where member is not TypeDeclarationSyntax && (type.IsEntire || _taken.Contains(member))
           let text = ((MemberDeclarationSyntax)new Bare().Visit(member)).NormalizeWhitespace(eol: "\n").ToFullString()
           let lines = text.Count(static c => c == '\n') + 1
           orderby lines descending
           select $"{lines}\t{of.Key}\t{type.Key}\t{string.Join(",", NamesOf(member))}\t{_why.GetValueOrDefault(type.Key + "\t(whole)", type.IsWhole ? ": inside" : "").TrimStart(':', ' ')}\t{text.Replace('\n', ' ')}";

    private Declared Find(string project, TypeDeclarationSyntax syntax)
    {
        var outer = syntax.Parent is TypeDeclarationSyntax around ? Find(project, around) : null;
        var name = syntax.TypeParameterList?.Parameters.Count is { } arity ? $"{syntax.Identifier.Text}`{arity}" : syntax.Identifier.Text;
        var space = string.Join(".", syntax.Ancestors().OfType<BaseNamespaceDeclarationSyntax>().Reverse().Select(static one => one.Name.ToString()));
        var key = outer != null ? $"{outer.Key}+{name}" : space.Length > 0 ? $"{space}.{name}" : name;
        if (!_types[project].TryGetValue(key, out var type))
        {
            _types[project][key] = type = new(key, outer);
            outer?.Nested.Add(type);
        }
        if (_typeOf.TryAdd(syntax, type)) type.Parts.Add(syntax);
        return type;
    }

    // ---- What is there -----------------------------------------------------------------------------------------------------

    private static bool Has(MemberDeclarationSyntax member, SyntaxKind modifier) => member.Modifiers.Any(modifier);

    /// <summary>Whether nobody but its type sees a member.</summary>
    private static bool IsPrivate(MemberDeclarationSyntax member)
        => member.Parent is not InterfaceDeclarationSyntax && !IsExplicit(member) && !Has(member, SyntaxKind.PublicKeyword) && !Has(member, SyntaxKind.InternalKeyword) && !Has(member, SyntaxKind.ProtectedKeyword)
            && !(member is ConstructorDeclarationSyntax && Has(member, SyntaxKind.StaticKeyword)) && member is not DestructorDeclarationSyntax;

    private static bool IsExplicit(MemberDeclarationSyntax member) => member switch
    {
        MethodDeclarationSyntax { ExplicitInterfaceSpecifier: not null } or PropertyDeclarationSyntax { ExplicitInterfaceSpecifier: not null } or IndexerDeclarationSyntax { ExplicitInterfaceSpecifier: not null } or EventDeclarationSyntax { ExplicitInterfaceSpecifier: not null } => true,
        _ => false,
    };

    private static IEnumerable<string> NamesOf(MemberDeclarationSyntax member) => member switch
    {
        BaseTypeDeclarationSyntax type => [type.Identifier.Text],
        DelegateDeclarationSyntax calls => [calls.Identifier.Text],
        MethodDeclarationSyntax method => [method.Identifier.Text],
        PropertyDeclarationSyntax property => [property.Identifier.Text],
        EventDeclarationSyntax one => [one.Identifier.Text],
        BaseFieldDeclarationSyntax field => field.Declaration.Variables.Select(static one => one.Identifier.Text),
        ConstructorDeclarationSyntax made => [made.Modifiers.Any(SyntaxKind.StaticKeyword) ? "static" : "new"],
        DestructorDeclarationSyntax => ["Finalize"],
        IndexerDeclarationSyntax => ["this[]", "Item"],
        ConversionOperatorDeclarationSyntax to => [to.ImplicitOrExplicitKeyword.IsKind(SyntaxKind.ImplicitKeyword) ? "op_Implicit" : "op_Explicit"],
        OperatorDeclarationSyntax sign => [ShimEmitter.OperatorName(sign.OperatorToken.Text, sign.ParameterList.Parameters.Count)],
        _ => [],
    };

    private static ParameterListSyntax? ParametersOf(MemberDeclarationSyntax member) => (member as BaseMethodDeclarationSyntax)?.ParameterList;

    /// <summary>Whether a member would be there without being taken: applications see it, or somebody names it.</summary>
    private bool IsThere(Declared type, MemberDeclarationSyntax member)
        => !IsPrivate(member) && (!Has(member, SyntaxKind.InternalKeyword) && !(Has(member, SyntaxKind.PrivateKeyword) && Has(member, SyntaxKind.ProtectedKeyword)) || Has(member, SyntaxKind.ProtectedKeyword) && !Has(member, SyntaxKind.PrivateKeyword)
            || NamesOf(member).Any(Words.Contains) || member is ConstructorDeclarationSyntax && Words.Contains(type.Name));

    /// <summary>Whether a type is there: applications see it, or somebody names it or a method it gives to other types.</summary>
    private bool IsWritten(Declared type)
        => type.IsPublic || Words.Contains(type.Name) || type.Members.OfType<MethodDeclarationSyntax>().Any(one => one.ParameterList.Parameters.FirstOrDefault()?.Modifiers.Any(SyntaxKind.ThisKeyword) == true && Words.Contains(one.Identifier.Text));

    /// <summary>Whether a field is state: not a constant, nor something that is made once for all.</summary>
    private static bool IsState(MemberDeclarationSyntax member)
        => member is EventFieldDeclarationSyntax || member is FieldDeclarationSyntax && !Has(member, SyntaxKind.ConstKeyword) && !(Has(member, SyntaxKind.StaticKeyword) && Has(member, SyntaxKind.ReadOnlyKeyword));

    private static bool IsReadByGenerators(TypeDeclarationSyntax type)
        => type.Modifiers.Any(SyntaxKind.FileKeyword) || type.AttributeLists.Concat(type.Members.SelectMany(static member => member.AttributeLists)).SelectMany(static list => list.Attributes)
            .Any(static one => one.Name.ToString().Split('.')[^1] is "JsonSerializable" or "GeneratedComInterface" or "GeneratedComClass" or "InlineArray");

    /// <summary>Whether a property is a value the object keeps: with a setter, or only for its constructors.</summary>
    private static bool IsKept(MemberDeclarationSyntax member, bool isSet)
        => member is PropertyDeclarationSyntax { AccessorList.Accessors: var accessors } && !Has(member, SyntaxKind.StaticKeyword) && !Has(member, SyntaxKind.AbstractKeyword) && accessors.All(static one => one.Body is null && one.ExpressionBody is null)
            && (isSet || !accessors.Any(static one => one.IsKind(SyntaxKind.SetAccessorDeclaration) || one.IsKind(SyntaxKind.InitAccessorDeclaration)));

    /// <summary>The words of a member.</summary>
    private HashSet<string> WordsOf(SyntaxNode node)
    {
        if (_words.TryGetValue(node, out var words)) return words;
        words = node.DescendantTokens().Where(static token => token.IsKind(SyntaxKind.IdentifierToken)).Select(static token => token.ValueText).ToHashSet(StringComparer.Ordinal);
        foreach (var attribute in node.DescendantNodes().OfType<AttributeSyntax>()) words.Add(attribute.Name.ToString().Split('.')[^1] + "Attribute");
        return _words[node] = words;
    }

    // ---- What is taken -----------------------------------------------------------------------------------------------------

    private void Take(Declared type, MemberDeclarationSyntax member)
    {
        if (type.IsEntire || _written.Contains(member) || _left.Contains(member) || !_taken.Add(member)) return;
        IsChanged = true;
        _open.Enqueue((type, member));
    }

    private void MarkWhole(Declared type, string why)
    {
        if (type.IsWhole) return;
        IsChanged = true;
        _why[$"{type.Key}\t(whole)"] = $": {why}";
        if (type.Parts.Any(IsReadByGenerators))
            foreach (var one in type.All)
            {
                one.IsWhole = one.IsEntire = true;
                foreach (var part in one.Parts) Name(one, part);
            }
        else
        {
            type.IsWhole = true;
            foreach (var part in type.Parts) Name(type, part.WithMembers(default));
            Reach(type, null);
        }
    }

    /// <summary>What a source names has to be there, and what the types around it have for themselves too.</summary>
    private void Name(Declared type, SyntaxNode node)
    {
        var words = WordsOf(node);
        Words.UnionWith(words);
        foreach (var part in type.Parts)
            foreach (var use in part.SyntaxTree.GetCompilationUnitRoot().Usings)
                if (use.StaticKeyword.IsKind(SyntaxKind.StaticKeyword)) Words.UnionWith(WordsOf(use));
        for (var around = type; around is { IsEntire: false }; around = around.Outer) Use(around, words);
    }

    /// <summary>Takes what is reached of a type that is its source's: what applications see, what somebody names and what the runtime calls.</summary>
    private void Reach(Declared type, ShimEmitter? emitter)
    {
        if (type.IsEntire) return;
        foreach (var member in type.Members)
        {
            if (_taken.Contains(member) || _left.Contains(member) || !IsWanted(type, member, emitter)) continue;
            if (member is TypeDeclarationSyntax inner) MarkWhole(type.Nested.First(one => one.Parts.Contains(inner)), "in a type that is its source's");
            else Take(type, member);
        }
        foreach (var inner in type.Nested) if (!inner.IsWhole && inner.Members.Any(_taken.Contains)) MarkWhole(inner, "in a type that is its source's");
    }

    private bool IsWanted(Declared type, MemberDeclarationSyntax member, ShimEmitter? emitter)
    {
        if (member is ConstructorDeclarationSyntax or DestructorDeclarationSyntax or OperatorDeclarationSyntax or ConversionOperatorDeclarationSyntax || IsExplicit(member) || Has(member, SyntaxKind.OverrideKeyword)) return true;
        if (member is BaseFieldDeclarationSyntax field && !Has(member, SyntaxKind.ConstKeyword))
        {
            // The layout of a structure, and what somebody else is told when the value is made.
            if (!Has(member, SyntaxKind.StaticKeyword) && type.Parts[0].Kind() is SyntaxKind.StructDeclaration or SyntaxKind.RecordStructDeclaration) return true;
            if (field.Declaration.Variables.Any(static one => one.Initializer?.DescendantNodes().Any(static node => node is InvocationExpressionSyntax) == true)) return true;
        }
        if (IsPrivate(member)) return type.IsShared && NamesOf(member).Any(Words.Contains);
        return IsThere(type, member) && (emitter is null ? type.IsPublic : !NamesOf(member).All(name => emitter.IsUnused(type.Key, name)));
    }

    /// <summary>Takes what a type alone has of what is named: private members, events, as they are raised by the class only, and what the class only sets.</summary>
    private void Use(Declared type, HashSet<string> names)
    {
        foreach (var member in type.Members)
        {
            if (!NamesOf(member).Any(names.Contains)) continue;
            if (member is TypeDeclarationSyntax inner) { if (IsPrivate(member) || type.IsWhole) MarkWhole(type.Nested.First(one => one.Parts.Contains(inner)), "private"); }
            else if (IsPrivate(member) || member is EventFieldDeclarationSyntax
                || member is PropertyDeclarationSyntax { AccessorList.Accessors: var accessors } && accessors.Any(static one => one.Modifiers.Any(SyntaxKind.PrivateKeyword))) Take(type, member);
        }
    }

    private void Close()
    {
        while (_open.TryDequeue(out var next))
        {
            var (type, member) = next;
            Name(type, member);
            var words = WordsOf(member);
            foreach (var part in type.Parts) if (part.BaseList is { } bases) Words.UnionWith(WordsOf(bases));
            // A parameter of the head of a class is seen in all of it.
            if (!type.IsWhole && type.Parts.Any(part => part is not RecordDeclarationSyntax && part.ParameterList is { } head && head.Parameters.Any(p => words.Contains(p.Identifier.Text)))) { MarkWhole(type, "a constructor in its head"); continue; }
            // The other part of a method that is written in two, and a constructor nobody else calls.
            foreach (var other in type.Members)
                if (Has(other, SyntaxKind.PartialKeyword) && other is MethodDeclarationSyntax twin && member is MethodDeclarationSyntax method && twin.Identifier.Text == method.Identifier.Text
                    || other is ConstructorDeclarationSyntax && IsPrivate(other) && (words.Contains(type.Name) || member.DescendantNodes().Any(static node => node is ImplicitObjectCreationExpressionSyntax or ConstructorInitializerSyntax { RawKind: (int)SyntaxKind.ThisConstructorInitializer }))) Take(type, other);
            if (type.IsWhole) continue;
            if (IsState(member))
            {
                var names = NamesOf(member).ToArray();
                foreach (var inside in type.All.Where(static one => !one.IsWhole))
                    foreach (var other in inside.Members.Where(other => other is not BaseTypeDeclarationSyntax and not DelegateDeclarationSyntax && IsThere(inside, other)))
                        if (names.Any(WordsOf(other).Contains)) Take(inside, other);
            }
            if (member is not ConstructorDeclarationSyntax || Has(member, SyntaxKind.StaticKeyword)) continue;
            TakeValues(type);
            // What only a constructor sets.
            foreach (var other in type.Members) if (IsKept(other, isSet: false) && NamesOf(other).Any(words.Contains)) Take(type, other);
        }
    }

    /// <summary>The values an object begins with.</summary>
    private void TakeValues(Declared type)
    {
        foreach (var member in type.Members)
            if (!Has(member, SyntaxKind.StaticKeyword) && !Has(member, SyntaxKind.ConstKeyword) && (member is PropertyDeclarationSyntax { Initializer: not null } || member is FieldDeclarationSyntax field && !IsPrivate(member) && field.Declaration.Variables.Any(static one => one.Initializer != null)))
                Take(type, member);
    }

    /// <summary>Tells the generator what is taken of the sources of a project: it does not write that.</summary>
    /// <param name="isWhole">Why a type is not to be taken in parts, or null.</param>
    public HashSet<string> Declare(string project, RuntimeKernelIndex kernel, Func<string, string?> isWhole)
    {
        var parts = new HashSet<string>(StringComparer.Ordinal);
        foreach (var type in _types.GetValueOrDefault(project, []).Values)
        {
            foreach (var member in type.Members.Where(_left.Contains)) kernel.Leave(member, type.Key);
            if (type is { IsWhole: false, IsHidden: true }) continue;
            if (!type.IsWhole && IsWritten(type) && (kernel.DeclaredTypes.Contains(type.Key) ? "a part is written by hand" : isWhole(type.Key)) is { } why) { MarkWhole(type, why); Close(); }
            if (type.IsWhole)
            {
                if (type.IsGiven || type.IsCompleted) continue;
                if (type.Parts.Any(RuntimeKernelIndex.HasInterface)) kernel.AddInterface(type.Key);
                foreach (var part in type.Parts.Cast<MemberDeclarationSyntax>().Concat(type.IsEntire ? type.Parts.SelectMany(static part => part.DescendantNodes()).OfType<MemberDeclarationSyntax>() : type.Members.Where(_taken.Contains)).Where(static node => node is BaseTypeDeclarationSyntax or DelegateDeclarationSyntax))
                    if (KeyIn(type, part) is { } key) { kernel.DeclaredTypes.Add(key); kernel.LinkedTypes.Add(key); }
                continue;
            }
            parts.Add(type.Key);
            if (type.HasOnlyImplicitConstructor) kernel.TypesWithCtorParamCounts.Add($"{type.Key}::0");
            // What is not taken the generator writes: code of other classes may name it. Of an internal method it may not know enough.
            foreach (var member in type.Members.Where(member => !_taken.Contains(member) && !IsPrivate(member) && (member is ConstructorDeclarationSyntax || Has(member, SyntaxKind.PublicKeyword)))) kernel.LeftMembers.UnionWith(RuntimeKernelIndex.Keys(member, type.Key));
            foreach (var member in type.Members.Where(_taken.Contains))
            {
                _given.Add(member);
                foreach (var key in RuntimeKernelIndex.Keys(member, type.Key)) kernel.ExplicitMembers.Add(key);
                if (member is ConstructorDeclarationSyntax made && !Has(member, SyntaxKind.StaticKeyword)) kernel.TypesWithCtorParamCounts.Add($"{type.Key}::{made.ParameterList.Parameters.Count}");
            }
        }
        foreach (var source in _sources.GetValueOrDefault(project, []))
            kernel.Add(source.Unit.WithMembers(SyntaxFactory.List(source.Unit.Members.Select(one => source.IsGiven ? Kept(one) : Completed(one)).OfType<MemberDeclarationSyntax>())));
        return parts;
    }

    /// <summary>The types of a project of which something is taken, but not all.</summary>
    public HashSet<string> Mixed(string project)
        => _types.GetValueOrDefault(project, []).Values.Where(type => !type.IsWhole && (type.HasOnlyImplicitConstructor || type.Members.Any(_taken.Contains))).Select(static type => type.Key).ToHashSet(StringComparer.Ordinal);

    private static string? KeyIn(Declared type, MemberDeclarationSyntax node)
    {
        if (node is TypeDeclarationSyntax same && type.Parts.Contains(same)) return type.Key;
        if (node.Parent is not TypeDeclarationSyntax around || !type.Parts.Contains(around)) return null;
        var (name, arity) = node switch
        {
            TypeDeclarationSyntax inner => (inner.Identifier.Text, inner.TypeParameterList?.Parameters.Count ?? 0),
            DelegateDeclarationSyntax calls => (calls.Identifier.Text, calls.TypeParameterList?.Parameters.Count ?? 0),
            _ => (((BaseTypeDeclarationSyntax)node).Identifier.Text, 0),
        };
        return $"{type.Key}+{name}{(arity > 0 ? $"`{arity}" : "")}";
    }

    /// <summary>Takes what the generator would have to guess.</summary>
    public void Take(string project, ShimEmitter emitter)
    {
        IsChanged |= emitter.HasNewNames;
        if (!_types.TryGetValue(project, out var types)) return;
        foreach (var type in types.Values.Where(static type => type.IsWhole).ToArray()) Reach(type, emitter);
        foreach (var type in types.Values.Where(static type => type is { IsWhole: false, IsHidden: false }))
            foreach (var member in type.Members)
            {
                // What runs with the first use of a type, after the last one of an object, or when the assembly is loaded.
                if (member.AttributeLists.SelectMany(static list => list.Attributes).Any(static one => one.Name.ToString().Contains("ModuleInitializer", StringComparison.Ordinal))) { Words.Add(type.Name); Take(type, member); }
                else if ((member is DestructorDeclarationSyntax || member is ConstructorDeclarationSyntax && Has(member, SyntaxKind.StaticKeyword)) && IsWritten(type)) Take(type, member);
            }
        // The fields a body of `net` in bind.json names are those of the source.
        foreach (var (key, body) in emitter.BodiesOfNet)
            if (body.Contains('_') && Split(types, key) is (var of, _) && !of.IsEntire) Use(of, OwnField().Matches(body).Select(static one => one.Value).ToHashSet(StringComparer.Ordinal));
        Close();
        foreach (var missing in emitter.Guessed.Concat(emitter.Unsure).Concat(emitter.Binder?.Unbound ?? []).Distinct().ToArray())
        {
            if (missing.EndsWith("\tthere is no such type", StringComparison.Ordinal))
            {
                var key = missing[..missing.IndexOf('\t')];
                foreach (var all in _types.Values) if (all.TryGetValue(key, out var absent) && Words.Add(absent.Name)) IsChanged = true;
                if (key[(key.LastIndexOfAny(['.', '+']) + 1)..].Split('`')[0] is var name && _names.Contains(name) && Words.Add(name)) IsChanged = true;
                continue;
            }
            if (Split(types, missing) is not (var type, var member) || type.IsWhole) continue;
            Resolve(type, member);
            Close();
        }
        // A type of which something else is not known than its members.
        if (!IsChanged)
            foreach (var (key, why) in emitter.LeftOut)
                if (types.TryGetValue(key, out var type) && !type.IsWhole) MarkWhole(type, $"{why.Replace('\t', '.')} is not known");
        foreach (var type in types.Values.Where(static type => !type.IsWhole))
        {
            if (!emitter.IsRecord(type.Key)) type.IsPlain = true;
            var taken = type.Members.Where(_taken.Contains).ToArray();
            if (taken.Length > 0 && emitter.IsOwned(type.Key)) { MarkWhole(type, "FerroUI has its object, and a part is taken"); continue; }
            // An object of FerroUI has no state here, and the fields of a value are those the generator writes.
            if (taken.Length == 0 || emitter.FieldsOf(type.Key) is not { } fields) continue;
            if (taken.FirstOrDefault(static one => IsKept(one, isSet: true)) is PropertyDeclarationSyntax kept) { MarkWhole(type, $"FerroUI has its state, and {kept.Identifier.Text} is set here"); continue; }
            foreach (var member in taken.OfType<FieldDeclarationSyntax>().Where(static field => !Has(field, SyntaxKind.StaticKeyword) && !Has(field, SyntaxKind.ConstKeyword)).ToArray())
                if (NamesOf(member).All(fields.Contains)) { _taken.Remove(member); _written.Add(member); }
                else { MarkWhole(type, $"FerroUI has its state, and {string.Join(", ", NamesOf(member))} is another one"); break; }
        }
        Close();
    }

    /// <summary>Leaves to the generator the members that it writes as they are (<see cref="ShimEmitter.WrittenToo"/>). Without a member another one
    /// may be a guess: what is not written any more is taken again.</summary>
    public void Leave(string project, ShimEmitter emitter, System.Reflection.Assembly assembly)
    {
        if (!_types.TryGetValue(project, out var types)) return;
        var untouched = _sources[project].Where(static source => source.Untouched != null).ToDictionary(static source => source.Unit.SyntaxTree, static source => source.Untouched!);
        foreach (var type in types.Values) type.IsNamed |= emitter.IsAbsent(assembly, type.Key);
        // A type that two sources have has some members twice.
        var known = (from type in types.Values where !type.IsEntire && (!type.IsPart || type.IsWhole && type.Parts.All(static part => part.ParameterList is null && part.Kind() is SyntaxKind.ClassDeclaration or SyntaxKind.StructDeclaration)) from member in type.Members where _left.Contains(member) || _taken.Contains(member) && _asked.Add(member)
                     where RuntimeKernelIndex.Keys(member, type.Key).Any() group (Type: type, Member: member) by RuntimeKernelIndex.Keys(member, type.Key).First()).ToDictionary(static one => one.Key, static one => one.ToArray(), StringComparer.Ordinal);
        var written = emitter.WrittenToo(known.Keys.ToHashSet(StringComparer.Ordinal), assembly);
        foreach (var (key, same) in known)
        {
            var text = written.GetValueOrDefault(key);
            bool isLeft = text != null && same.All(one => IsLeft(one.Member, text) && (_left.Contains(one.Member) || untouched.GetValueOrDefault(one.Member.SyntaxTree)?.Contains(one.Member.NormalizeWhitespace().ToFullString()) != false));
            foreach (var (type, member) in same)
            {
                if (!isLeft && _left.Remove(member)) Take(type, member);
                else if (isLeft && _left.Add(member))
                {
                    _taken.Remove(member);
                    _given.Remove(member);
                    IsChanged = true;
                }
            }
        }
        Close();
    }

    /// <summary>Whether the generator may write a member that it writes as it is: one with a value of its own, or with an instruction for the compiler, is taken.</summary>
    private static bool IsLeft(MemberDeclarationSyntax member, string written)
        => InheritedBy(member.Modifiers.Select(static word => word.Text)).SequenceEqual(InheritedBy(written.Split('(', '{')[0].Split(' '))) && !member.Modifiers.Any(SyntaxKind.VolatileKeyword)
            && !member.DescendantNodes().OfType<AttributeSyntax>().Any(static one => one.Name.ToString() is "MethodImpl") && member switch
        {
            PropertyDeclarationSyntax { Initializer: null, AccessorList: var accessors } p => p.ExpressionBody != null || accessors!.Accessors.Any(static one => one.Body != null || one.ExpressionBody != null) == !written.Contains("get;", StringComparison.Ordinal),
            PropertyDeclarationSyntax => false,
            // A constant is what the API says of it; any other value a field begins with is said in the source.
            FieldDeclarationSyntax { Declaration.Variables: [var one] } => one.Initializer is null ? !written.Contains('=') : Has(member, SyntaxKind.ConstKeyword),
            EventFieldDeclarationSyntax { Declaration.Variables: [{ Initializer: null }] } => !written.Contains('{'),
            BaseFieldDeclarationSyntax => false,
            _ => true,
        };

    /// <summary>The words that say what a derived class has to do with a member.</summary>
    private static IEnumerable<string> InheritedBy(IEnumerable<string> words) => words.Where(static word => word is "abstract" or "override" or "sealed" or "virtual").Order();

    /// <summary>The type and the member something missing is of: `Type\tMember`, or `Type.Member: why`.</summary>
    private static (Declared Type, string Member)? Split(Dictionary<string, Declared> types, string missing)
    {
        if (missing.IndexOf('\t') is >= 0 and var tab) return types.TryGetValue(missing[..tab], out var type) ? (type, missing[(tab + 1)..]) : null;
        var text = missing.Split(": ")[0];
        int end = text.IndexOf('(') is >= 0 and var open ? open : text.Length;
        for (int dot = text.LastIndexOf('.', end - 1); dot > 0; dot = text.LastIndexOf('.', dot - 1))
            if (types.TryGetValue(text[..dot], out var found)) return (found, text[(dot + 1)..]);
        return null;
    }

    private void Resolve(Declared type, string member)
    {
        int open = member.IndexOf('(');
        var name = open >= 0 ? member[..open] : member;
        name = Accessor().Replace(name[(name.LastIndexOf('.') + 1)..], "");
        string[]? parameters = open < 0 ? null : member[(open + 1)..member.IndexOf(')', open)].Split(',', StringSplitOptions.RemoveEmptyEntries);
        var named = type.Members.Where(one => NamesOf(one).Contains(name)).ToArray();
        if (parameters != null)
        {
            var counted = named.Where(one => ParametersOf(one) is not { } list || list.Parameters.Count == parameters.Length).ToArray();
            var exact = counted.Where(one => ParametersOf(one) is not { } list || list.Parameters.Select(static p => Short(p.Type!.ToString())).SequenceEqual(parameters.Select(Short))).ToArray();
            named = exact.Length > 0 ? exact : counted;
        }
        // What an interface asks for has its own answer, where there is one.
        if (member.Contains('.') && named.Where(IsExplicit).ToArray() is { Length: > 0 } answers) named = answers;
        if (named.Length > 0 && named.All(_given.Contains)) { MarkWhole(type, $"{member} is missing with its source"); return; }
        if (named.Length > 0)
        {
            _why.TryAdd($"{type.Key}\t{member}", "");
            foreach (var one in named) Take(type, one);
            return;
        }
        if (name == "new" && parameters is { Length: 0 } && !type.HasOnlyImplicitConstructor && !type.Members.Any(static one => one is ConstructorDeclarationSyntax && !Has(one, SyntaxKind.StaticKeyword)) && type.Parts.All(static part => part.ParameterList is null))
        {
            _why.TryAdd($"{type.Key}\t{member}", "");
            type.HasOnlyImplicitConstructor = IsChanged = true;
            TakeValues(type);
            return;
        }
        MarkWhole(type, $"{member} is not in its source");
    }

    /// <summary>The name of a type without what it is made of.</summary>
    private static string Short(string type)
    {
        var name = RuntimeKernelIndex.NormalizeType(type.TrimEnd('&').Trim());
        return name.IndexOf('<') is >= 0 and var of ? name[..of] : name;
    }

    [GeneratedRegex(@"\b_[a-z]\w*")]
    private static partial Regex OwnField();

    [GeneratedRegex("^(get|set|add|remove)_")]
    private static partial Regex Accessor();

    // ---- What is written ---------------------------------------------------------------------------------------------------

    /// <summary>The sources of a project without what the generator writes.</summary>
    public List<(string Name, string Code)> Write(string project)
    {
        static string NameOf(Source source) => Path.GetFileNameWithoutExtension(source.File).Trim() + ".g.cs";
        var written = new List<(string, string)>();
        var names = _sources.GetValueOrDefault(project, []).Where(static source => source.IsGiven).Select(NameOf).ToHashSet(StringComparer.OrdinalIgnoreCase);
        void Add(string name, string what, string code) => written.Add((name, $"// <auto-generated>{what}</auto-generated>\n#nullable enable\n#pragma warning disable\n{code}\n"));
        foreach (var source in _sources.GetValueOrDefault(project, []))
        {
            if (Text(source) is not { } code) continue;
            if (source.IsGiven)
            {
                Add(NameOf(source), $"{Path.GetFileName(source.File)} of the original, without what this package has of its own (originals.json)", code);
                continue;
            }
            var parts = Path.ChangeExtension(source.File, null).Split('/');
            var name = parts[^1].Trim();
            for (int above = parts.Length - 2; !names.Add(name + ".g.cs"); above--) name = $"{parts[above]}.{name}";
            Add(name + ".g.cs", $"What the generator does not write of {source.File}", code);
        }
        return written;
    }

    private string? Text(Source source)
    {
        var members = source.Unit.Members.Select(Kept).OfType<MemberDeclarationSyntax>().ToArray();
        if (members.Length == 0) return null;
        var unit = source.Unit.WithMembers(SyntaxFactory.List(members));
        var words = members.SelectMany(WordsOf).ToHashSet(StringComparer.Ordinal);
        var called = members.SelectMany(static member => member.DescendantNodes()).OfType<InvocationExpressionSyntax>().Select(static call => call.Expression switch
        {
            MemberAccessExpressionSyntax of => of.Name.Identifier.Text,
            MemberBindingExpressionSyntax of => of.Name.Identifier.Text,
            _ => "",
        }).ToHashSet(StringComparer.Ordinal);
        // A query names none of the methods it calls.
        if (members.Any(static member => member.DescendantNodes().Any(static node => node is QueryExpressionSyntax))) called.Add("Select");
        unit = unit.WithUsings(SyntaxFactory.List(unit.Usings.Where(use => use.Alias is { } alias ? words.Contains(alias.Name.Identifier.Text)
            : use.StaticKeyword.IsKind(SyntaxKind.StaticKeyword) || Namespaces?.IsUsed(use.Name!.ToString(), words, called) != false)));
        return ((CompilationUnitSyntax)new Bare().Visit(unit)).NormalizeWhitespace(eol: "\n").ToFullString();
    }

    /// <summary>What is written of a source that the generator completes.</summary>
    private MemberDeclarationSyntax? Completed(MemberDeclarationSyntax node) => node switch
    {
        BaseNamespaceDeclarationSyntax space => In(space, Completed),
        TypeDeclarationSyntax type when _typeOf[type].IsCompleted => Kept(type),
        _ => null,
    };

    private static MemberDeclarationSyntax? In(BaseNamespaceDeclarationSyntax space, Func<MemberDeclarationSyntax, MemberDeclarationSyntax?> kept)
    {
        var inside = SyntaxFactory.List(space.Members.Select(kept).OfType<MemberDeclarationSyntax>());
        return inside.Count == 0 ? null : space is NamespaceDeclarationSyntax block ? block.WithMembers(inside) : ((FileScopedNamespaceDeclarationSyntax)space).WithMembers(inside);
    }

    private static TypeDeclarationSyntax InParts(TypeDeclarationSyntax type) => type.Modifiers.Any(SyntaxKind.PartialKeyword) ? type : (TypeDeclarationSyntax)type.AddModifiers(SyntaxFactory.Token(SyntaxKind.PartialKeyword));

    private MemberDeclarationSyntax? Kept(MemberDeclarationSyntax node)
    {
        if (node is BaseNamespaceDeclarationSyntax space) return In(space, Kept);
        if (node is not TypeDeclarationSyntax type) return _taken.Contains(node) ? node : null;
        if (_typeOf[type].IsEntire) return node;
        var members = type.Members.Select(Kept).OfType<MemberDeclarationSyntax>().ToArray();
        if (_typeOf[type] is { IsWhole: true } whole)
        {
            bool isShared = whole.Members.Any(_left.Contains);
            if (members.Length == 0 && whole is { IsCompleted: true, IsPart: false } && isShared) return null;
            var kept = members.SequenceEqual(type.Members) ? type : type.WithMembers(SyntaxFactory.List(members));
            return whole.IsCompleted || isShared ? InParts(kept) : kept;
        }
        if (members.Length == 0) return null;
        // What a type is, and what it is derived from, the generator writes.
        var bare = type.WithMembers(SyntaxFactory.List(members)).WithAttributeLists(default).WithBaseList(null).WithParameterList(null).WithConstraintClauses(default);
        if (bare.TypeParameterList is { } open) bare = bare.WithTypeParameterList(open.WithParameters(SyntaxFactory.SeparatedList(open.Parameters.Select(static one => one.WithAttributeLists(default)))));
        if (bare.OpenBraceToken.IsMissing || bare.OpenBraceToken.IsKind(SyntaxKind.None)) bare = (TypeDeclarationSyntax)bare.WithOpenBraceToken(SyntaxFactory.Token(SyntaxKind.OpenBraceToken)).WithCloseBraceToken(SyntaxFactory.Token(SyntaxKind.CloseBraceToken)).WithSemicolonToken(default);
        if (_typeOf[type].IsPlain && bare is RecordDeclarationSyntax record)
            bare = record.IsKind(SyntaxKind.RecordStructDeclaration) ? SyntaxFactory.StructDeclaration(default, record.Modifiers, record.Identifier, record.TypeParameterList, null, record.ConstraintClauses, record.Members)
                : SyntaxFactory.ClassDeclaration(default, record.Modifiers, record.Identifier, record.TypeParameterList, null, record.ConstraintClauses, record.Members);
        return InParts(bare);
    }

    /// <summary>Comments and directives stay with the original.</summary>
    internal sealed class Bare : CSharpSyntaxRewriter
    {
        public override SyntaxTrivia VisitTrivia(SyntaxTrivia trivia) => trivia.IsKind(SyntaxKind.WhitespaceTrivia) || trivia.IsKind(SyntaxKind.EndOfLineTrivia) ? trivia : default;
    }
}
