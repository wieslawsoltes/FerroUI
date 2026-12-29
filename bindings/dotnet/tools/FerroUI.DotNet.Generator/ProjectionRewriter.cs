using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.RegularExpressions;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.CSharp.Syntax;

namespace FerroUI.DotNet.Generator;

/// <summary>
/// Roslyn syntax rewriter that projects generated or runtime C# source from one <see cref="ProjectionIdentity"/>
/// to another (namespaces, types, members, attributes, preprocessor symbols, and framework literals).
/// </summary>
internal sealed class ProjectionRewriter : CSharpSyntaxRewriter
{
    private readonly ProjectionIdentity _from;
    private readonly ProjectionIdentity _to;
    private readonly HashSet<string>? _allowedApiIdentifiers;
    private readonly bool _rewriteSupport;
    private readonly string _fromLower;
    private readonly string _toLower;
    private readonly string _fromAbiPrefix;
    private readonly string _toAbiPrefix;

    public ProjectionRewriter(
        ProjectionIdentity from,
        ProjectionIdentity to,
        HashSet<string>? allowedApiIdentifiers = null,
        bool rewriteSupport = false) : base(visitIntoStructuredTrivia: true)
    {
        _from = from;
        _to = to;
        _allowedApiIdentifiers = allowedApiIdentifiers;
        _rewriteSupport = rewriteSupport;
        _fromLower = from.TypePrefix.ToLowerInvariant();
        _toLower = to.TypePrefix.ToLowerInvariant();
        _fromAbiPrefix = from.AbiStem + "_";
        _toAbiPrefix = to.AbiStem + "_";
    }

    public static string Rewrite(string code, ProjectionProfile profile)
    {
        var result = profile.IsIdentity ? code : Rewrite(code, profile.Source, profile.Target, allowedApiIdentifiers: null, rewriteSupport: false);
        if (profile.Target.SupportPrefix != "FerroUI.DotNet")
            result = result.Replace("FerroUI.DotNet.", profile.Target.SupportPrefix + ".", StringComparison.Ordinal);
        if (profile.Target.AbiNamespacePrefix != "FerroUI.Abi")
            result = result.Replace("FerroUI.Abi.", profile.Target.AbiNamespacePrefix + ".", StringComparison.Ordinal);
        return result;
    }

    public static string Rewrite(
        string code,
        ProjectionIdentity from,
        ProjectionIdentity to,
        HashSet<string>? allowedApiIdentifiers,
        bool rewriteSupport)
    {
        var symbols = new[] { "NET", from.RemoteProtocolDefine, to.RemoteProtocolDefine, "NET5_0_OR_GREATER", "NET6_0_OR_GREATER", "NET7_0_OR_GREATER", "NET8_0_OR_GREATER", "NET9_0_OR_GREATER", "NET10_0_OR_GREATER", "NET11_0_OR_GREATER" };
        var tree = CSharpSyntaxTree.ParseText(code, new CSharpParseOptions(LanguageVersion.Preview, preprocessorSymbols: symbols));
        var rewriter = new ProjectionRewriter(from, to, allowedApiIdentifiers, rewriteSupport);
        var rewritten = rewriter.Visit(tree.GetRoot()).ToFullString();
        return rewritten;
    }

    private bool ShouldPreserveSupportPrefix(SyntaxNode node)
    {
        // Walk up qualified names to check for external companion namespaces (e.g. FerroUI.SkiaSharp.*)
        // or Target.SupportPrefix / Target.AbiNamespacePrefix when !_rewriteSupport.
        SyntaxNode? cur = node;
        while (cur?.Parent is QualifiedNameSyntax or AliasQualifiedNameSyntax or MemberAccessExpressionSyntax)
            cur = cur.Parent;
        if (cur is null) return false;
        var text = cur.ToString().Replace("global::", "", StringComparison.Ordinal);
        if (text.StartsWith("FerroUI.SkiaSharp.", StringComparison.Ordinal) || text == "FerroUI.SkiaSharp")
            return true;
        if (_rewriteSupport) return false;
        return text.StartsWith(_to.SupportPrefix + ".", StringComparison.Ordinal)
               || text == _to.SupportPrefix
               || text.StartsWith(_to.AbiNamespacePrefix + ".", StringComparison.Ordinal)
               || text == _to.AbiNamespacePrefix;
    }

    private string MapIdentifier(string text, bool isNamespaceContext = false)
    {
        if (string.IsNullOrEmpty(text)) return text;
        bool verbatim = text[0] == '@';
        var raw = verbatim ? text[1..] : text;
        var mapped = MapRawIdentifier(raw, isNamespaceContext);
        if (mapped == raw) return text;
        return verbatim ? "@" + mapped : mapped;
    }

    private string MapRawIdentifier(string raw, bool isNamespaceContext)
    {
        if (_to.ExactIdentifierRenames.TryGetValue(raw, out var exact))
            return exact;

        // ABI namespace segment: <FromAbiStem>_<Rest> -> <ToAbiStem>_<Rest>
        if (raw.StartsWith(_fromAbiPrefix, StringComparison.Ordinal))
            return _toAbiPrefix + raw[_fromAbiPrefix.Length..];

        // Support ABI stem: e.g. FerroUI_DotNet_Interop -> ExampleUI_DotNet_Interop
        if (_rewriteSupport && raw.StartsWith(_from.SupportAbiStem + "_", StringComparison.Ordinal))
            return _to.SupportAbiStem + raw[_from.SupportAbiStem.Length..];

        // Public keys helper class (e.g. FerroPublicKeys -> ExamplePublicKeys)
        if (!string.IsNullOrEmpty(_from.PublicKeysClass) && raw == _from.PublicKeysClass && _from.PublicKeysClass != _to.PublicKeysClass)
            return _to.PublicKeysClass;

        // Preprocessor symbol
        if (raw == _from.RemoteProtocolDefine)
            return _to.RemoteProtocolDefine;

        // Compiled XAML namespace
        if (raw == _from.CompiledXamlNamespace)
            return _to.CompiledXamlNamespace;

        // Exact root namespace segment
        if (raw == _from.RootNamespace)
            return _to.RootNamespace;

        // If rewriting between two target profiles (e.g. FerroUI -> ExampleUI), restrict type/member prefix replacement
        // strictly to projected UI API identifiers so internal runtime bridge types (FerroNative, FerroOwned, FerroIds, ...) stay untouched!
        if (_allowedApiIdentifiers is not null)
        {
            if (raw.Contains(_from.TypePrefix, StringComparison.Ordinal))
            {
                if (_allowedApiIdentifiers.Contains(raw))
                    return raw.Replace(_from.TypePrefix, _to.TypePrefix, StringComparison.Ordinal);
                return raw;
            }
            if (raw.Contains(_fromLower, StringComparison.Ordinal))
            {
                if (raw == _fromLower || raw == _fromLower + "Object" || raw == _fromLower + "Property" || raw == _fromLower + "Context"
                    || raw == _fromLower + "_object" || raw == "__" + _fromLower + "_object")
                    return raw.Replace(_fromLower, _toLower, StringComparison.Ordinal);
                return raw;
            }
            return raw;
        }

        // Source -> Target rewrite: any identifier carrying Source.TypePrefix is part of the projected API.
        if (raw.Contains(_from.TypePrefix, StringComparison.Ordinal))
            return raw.Replace(_from.TypePrefix, _to.TypePrefix, StringComparison.Ordinal);

        if (raw.Contains(_fromLower, StringComparison.Ordinal))
            return raw.Replace(_fromLower, _toLower, StringComparison.Ordinal);

        return raw;
    }

    private string MapStringValue(string value)
    {
        if (string.IsNullOrEmpty(value)) return value;
        var s = value;

        if (!string.IsNullOrEmpty(_from.XmlNamespace) && _from.XmlNamespace != _to.XmlNamespace)
            s = s.Replace(_from.XmlNamespace, _to.XmlNamespace, StringComparison.Ordinal);

        if (!string.IsNullOrEmpty(_from.ResourcesBlob) && _from.ResourcesBlob != _to.ResourcesBlob)
            s = s.Replace(_from.ResourcesBlob, _to.ResourcesBlob, StringComparison.Ordinal);

        if (!string.IsNullOrEmpty(_from.AssetScheme) && _from.AssetScheme != _to.AssetScheme)
        {
            if (s == _from.AssetScheme) return _to.AssetScheme;
            s = s.Replace(_from.AssetScheme + "://", _to.AssetScheme + "://", StringComparison.Ordinal);
        }

        if (!string.IsNullOrEmpty(_from.CompiledXamlNamespace) && _from.CompiledXamlNamespace != _to.CompiledXamlNamespace)
            s = s.Replace(_from.CompiledXamlNamespace, _to.CompiledXamlNamespace, StringComparison.Ordinal);

        if (!string.IsNullOrEmpty(_from.EnvPrefix) && _from.EnvPrefix != _to.EnvPrefix)
            s = s.Replace(_from.EnvPrefix, _to.EnvPrefix, StringComparison.Ordinal);

        if (_rewriteSupport && _from.SupportPrefix != _to.SupportPrefix)
            s = s.Replace(_from.SupportPrefix + ".", _to.SupportPrefix + ".", StringComparison.Ordinal);

        // Exact assembly / root namespace string
        if (s == _from.RootNamespace) return _to.RootNamespace;
        if (s == _from.AssemblyPrefix) return _to.AssemblyPrefix;

        // Assembly / namespace prefix inside strings (e.g. "SourceUI.Controls", "SourceUI.Base, PublicKey=...")
        // Avoid touching SupportPrefix or AbiNamespacePrefix when !_rewriteSupport!
        if (_from.RootNamespace != _to.RootNamespace)
        {
            s = Regex.Replace(s, $@"\b{Regex.Escape(_from.RootNamespace)}\.(?!DotNet\.|Abi\.)", _to.RootNamespace + ".");
            s = Regex.Replace(s, $@"\b{Regex.Escape(_from.RootNamespace)}(?=, PublicKey=)", _to.RootNamespace);
        }

        if (_from.TypePrefix != _to.TypePrefix)
        {
            if (_allowedApiIdentifiers is null)
            {
                s = s.Replace(_from.TypePrefix, _to.TypePrefix, StringComparison.Ordinal);
                s = s.Replace(_fromLower + "-remote", _toLower + "-remote", StringComparison.Ordinal);
                s = s.Replace("non-" + _fromLower, "non-" + _toLower, StringComparison.Ordinal);
                s = s.Replace(" " + _fromLower + " ", " " + _toLower + " ", StringComparison.Ordinal);
                if (s.Contains(_fromLower, StringComparison.OrdinalIgnoreCase) && s.Contains("://", StringComparison.Ordinal))
                    s = Regex.Replace(s, $@"https?://[\w.-]*{Regex.Escape(_fromLower)}[\w.-]*/?\S*", _to.XmlNamespace, RegexOptions.IgnoreCase);
            }
            else
            {
                foreach (var api in _allowedApiIdentifiers.OrderByDescending(static x => x.Length))
                    if (s.Contains(api, StringComparison.Ordinal))
                        s = s.Replace(api, api.Replace(_from.TypePrefix, _to.TypePrefix, StringComparison.Ordinal), StringComparison.Ordinal);
            }
        }

        return s;
    }

    private SyntaxToken RewriteIdentToken(SyntaxToken token, bool isNamespaceContext = false)
    {
        if (token.IsKind(SyntaxKind.None)) return token;
        var mapped = MapIdentifier(token.Text, isNamespaceContext);
        if (mapped == token.Text) return token;
        return SyntaxFactory.Identifier(token.LeadingTrivia, mapped, token.TrailingTrivia);
    }

    public override SyntaxNode? VisitNamespaceDeclaration(NamespaceDeclarationSyntax node)
    {
        var rewritten = (NamespaceDeclarationSyntax)base.VisitNamespaceDeclaration(node)!;
        return rewritten.WithName(RewriteQualifiedName(rewritten.Name));
    }

    public override SyntaxNode? VisitFileScopedNamespaceDeclaration(FileScopedNamespaceDeclarationSyntax node)
    {
        var rewritten = (FileScopedNamespaceDeclarationSyntax)base.VisitFileScopedNamespaceDeclaration(node)!;
        return rewritten.WithName(RewriteQualifiedName(rewritten.Name));
    }

    private NameSyntax RewriteQualifiedName(NameSyntax name)
    {
        if (!_rewriteSupport)
        {
            var full = name.ToString().Replace("global::", "", StringComparison.Ordinal);
            if (full == _to.SupportPrefix || full.StartsWith(_to.SupportPrefix + ".", StringComparison.Ordinal))
                return name;
        }
        return name;
    }

    public override SyntaxNode? VisitQualifiedName(QualifiedNameSyntax node)
    {
        if (_rewriteSupport)
        {
            var raw = node.ToString();
            if (raw == _from.SupportPrefix && _from.SupportPrefix != _to.SupportPrefix)
                return SyntaxFactory.ParseName(_to.SupportPrefix).WithTriviaFrom(node);
            if (raw == _from.AbiNamespacePrefix && _from.AbiNamespacePrefix != _to.AbiNamespacePrefix)
                return SyntaxFactory.ParseName(_to.AbiNamespacePrefix).WithTriviaFrom(node);
        }
        return base.VisitQualifiedName(node);
    }

    public override SyntaxNode? VisitIdentifierName(IdentifierNameSyntax node)
    {
        if (ShouldPreserveSupportPrefix(node))
        {
            // Still rewrite the ABI segment in FerroUI.Abi.<SourceStem>_* -> FerroUI.Abi.<TargetStem>_*
            if (node.Identifier.Text.StartsWith(_fromAbiPrefix, StringComparison.Ordinal))
                return node.WithIdentifier(RewriteIdentToken(node.Identifier));
            return node;
        }
        var isNs = node.Parent is QualifiedNameSyntax or AliasQualifiedNameSyntax or BaseNamespaceDeclarationSyntax or UsingDirectiveSyntax;
        return node.WithIdentifier(RewriteIdentToken(node.Identifier, isNs));
    }

    public override SyntaxNode? VisitGenericName(GenericNameSyntax node)
    {
        var visited = (GenericNameSyntax)base.VisitGenericName(node)!;
        return visited.WithIdentifier(RewriteIdentToken(visited.Identifier));
    }

    public override SyntaxNode? VisitClassDeclaration(ClassDeclarationSyntax node)
    {
        var v = (ClassDeclarationSyntax)base.VisitClassDeclaration(node)!;
        return v.WithIdentifier(RewriteIdentToken(v.Identifier));
    }

    public override SyntaxNode? VisitStructDeclaration(StructDeclarationSyntax node)
    {
        var v = (StructDeclarationSyntax)base.VisitStructDeclaration(node)!;
        return v.WithIdentifier(RewriteIdentToken(v.Identifier));
    }

    public override SyntaxNode? VisitInterfaceDeclaration(InterfaceDeclarationSyntax node)
    {
        var v = (InterfaceDeclarationSyntax)base.VisitInterfaceDeclaration(node)!;
        return v.WithIdentifier(RewriteIdentToken(v.Identifier));
    }

    public override SyntaxNode? VisitRecordDeclaration(RecordDeclarationSyntax node)
    {
        var v = (RecordDeclarationSyntax)base.VisitRecordDeclaration(node)!;
        return v.WithIdentifier(RewriteIdentToken(v.Identifier));
    }

    public override SyntaxNode? VisitEnumDeclaration(EnumDeclarationSyntax node)
    {
        var v = (EnumDeclarationSyntax)base.VisitEnumDeclaration(node)!;
        return v.WithIdentifier(RewriteIdentToken(v.Identifier));
    }

    public override SyntaxNode? VisitEnumMemberDeclaration(EnumMemberDeclarationSyntax node)
    {
        var v = (EnumMemberDeclarationSyntax)base.VisitEnumMemberDeclaration(node)!;
        return v.WithIdentifier(RewriteIdentToken(v.Identifier));
    }

    public override SyntaxNode? VisitDelegateDeclaration(DelegateDeclarationSyntax node)
    {
        var v = (DelegateDeclarationSyntax)base.VisitDelegateDeclaration(node)!;
        return v.WithIdentifier(RewriteIdentToken(v.Identifier));
    }

    public override SyntaxNode? VisitConstructorDeclaration(ConstructorDeclarationSyntax node)
    {
        var v = (ConstructorDeclarationSyntax)base.VisitConstructorDeclaration(node)!;
        return v.WithIdentifier(RewriteIdentToken(v.Identifier));
    }

    public override SyntaxNode? VisitDestructorDeclaration(DestructorDeclarationSyntax node)
    {
        var v = (DestructorDeclarationSyntax)base.VisitDestructorDeclaration(node)!;
        return v.WithIdentifier(RewriteIdentToken(v.Identifier));
    }

    public override SyntaxNode? VisitMethodDeclaration(MethodDeclarationSyntax node)
    {
        var v = (MethodDeclarationSyntax)base.VisitMethodDeclaration(node)!;
        return v.WithIdentifier(RewriteIdentToken(v.Identifier));
    }

    public override SyntaxNode? VisitPropertyDeclaration(PropertyDeclarationSyntax node)
    {
        var v = (PropertyDeclarationSyntax)base.VisitPropertyDeclaration(node)!;
        return v.WithIdentifier(RewriteIdentToken(v.Identifier));
    }

    public override SyntaxNode? VisitEventDeclaration(EventDeclarationSyntax node)
    {
        var v = (EventDeclarationSyntax)base.VisitEventDeclaration(node)!;
        return v.WithIdentifier(RewriteIdentToken(v.Identifier));
    }

    public override SyntaxNode? VisitVariableDeclarator(VariableDeclaratorSyntax node)
    {
        var v = (VariableDeclaratorSyntax)base.VisitVariableDeclarator(node)!;
        return v.WithIdentifier(RewriteIdentToken(v.Identifier));
    }

    public override SyntaxNode? VisitParameter(ParameterSyntax node)
    {
        var v = (ParameterSyntax)base.VisitParameter(node)!;
        return v.WithIdentifier(RewriteIdentToken(v.Identifier));
    }

    public override SyntaxNode? VisitTypeParameter(TypeParameterSyntax node)
    {
        var v = (TypeParameterSyntax)base.VisitTypeParameter(node)!;
        return v.WithIdentifier(RewriteIdentToken(v.Identifier));
    }

    public override SyntaxNode? VisitForEachStatement(ForEachStatementSyntax node)
    {
        var v = (ForEachStatementSyntax)base.VisitForEachStatement(node)!;
        return v.WithIdentifier(RewriteIdentToken(v.Identifier));
    }

    public override SyntaxNode? VisitSingleVariableDesignation(SingleVariableDesignationSyntax node)
    {
        var v = (SingleVariableDesignationSyntax)base.VisitSingleVariableDesignation(node)!;
        return v.WithIdentifier(RewriteIdentToken(v.Identifier));
    }

    public override SyntaxNode? VisitCatchDeclaration(CatchDeclarationSyntax node)
    {
        var v = (CatchDeclarationSyntax)base.VisitCatchDeclaration(node)!;
        return v.Identifier.IsKind(SyntaxKind.None) ? v : v.WithIdentifier(RewriteIdentToken(v.Identifier));
    }

    public override SyntaxNode? VisitNameColon(NameColonSyntax node)
    {
        var v = (NameColonSyntax)base.VisitNameColon(node)!;
        return v;
    }

    public override SyntaxNode? VisitLiteralExpression(LiteralExpressionSyntax node)
    {
        if (node.IsKind(SyntaxKind.StringLiteralExpression))
        {
            var oldVal = node.Token.ValueText;
            var newVal = MapStringValue(oldVal);
            if (newVal != oldVal)
            {
                var lit = SyntaxFactory.Literal(newVal)
                    .WithLeadingTrivia(node.Token.LeadingTrivia)
                    .WithTrailingTrivia(node.Token.TrailingTrivia);
                return node.WithToken(lit);
            }
        }
        return base.VisitLiteralExpression(node);
    }

    public override SyntaxToken VisitToken(SyntaxToken token)
    {
        var visited = base.VisitToken(token);
        if (visited.IsKind(SyntaxKind.InterpolatedStringTextToken))
        {
            var oldText = visited.Text;
            var newText = MapStringValue(oldText);
            if (newText != oldText)
                return SyntaxFactory.Token(visited.LeadingTrivia, SyntaxKind.InterpolatedStringTextToken, newText, MapStringValue(visited.ValueText), visited.TrailingTrivia);
        }
        if (visited.IsKind(SyntaxKind.XmlTextLiteralToken) || visited.IsKind(SyntaxKind.XmlTextLiteralNewLineToken))
        {
            var oldText = visited.Text;
            var newText = MapStringValue(oldText);
            if (newText != oldText)
                return SyntaxFactory.Token(visited.LeadingTrivia, visited.Kind(), newText, MapStringValue(visited.ValueText), visited.TrailingTrivia);
        }
        return visited;
    }

    public override SyntaxTrivia VisitTrivia(SyntaxTrivia trivia)
    {
        var visited = base.VisitTrivia(trivia);
        if (visited.IsKind(SyntaxKind.SingleLineCommentTrivia))
        {
            var text = visited.ToString();
            // Keep the header marker intact for pulled-source accounting.
            if (text.StartsWith("// <auto-generated>What the generator does not write of ", StringComparison.Ordinal))
                return visited;
            var updated = MapStringValue(text);
            if (updated != text)
                return SyntaxFactory.Comment(updated);
        }
        return visited;
    }
}
