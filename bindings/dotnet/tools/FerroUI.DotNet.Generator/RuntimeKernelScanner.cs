using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.CSharp.Syntax;

namespace FerroUI.DotNet.Generator;

/// <summary>
/// Scans handcrafted `Runtime/*.cs` files in each assembly project using Roslyn so the
/// generator cleanly merges via `partial` types and skips ONLY members already implemented
/// in the FerroUI Runtime Kernel.
/// </summary>
internal sealed class RuntimeKernelIndex
{
    private readonly ProjectionProfile? _profile;

    public RuntimeKernelIndex(ProjectionProfile? profile = null) => _profile = profile;

    public HashSet<string> DeclaredTypes { get; } = new(StringComparer.Ordinal);
    /// <summary>The types that are whole, in linked source files or as they are not partial: nothing is generated for them.</summary>
    public HashSet<string> LinkedTypes { get; } = new(StringComparer.Ordinal);
    /// <summary>Those of them whose members are all in <see cref="ExplicitMembers"/>: written here, they need not have those of the reference type.</summary>
    public HashSet<string> ListedTypes { get; } = new(StringComparer.Ordinal);
    public HashSet<string> ExplicitMembers { get; } = new(StringComparer.Ordinal);
    public HashSet<string> TypesWithCtorParamCounts { get; } = new(StringComparer.Ordinal);
    /// <summary>The types declared as records: the compiler compares them and says what they are.</summary>
    public HashSet<string> Records { get; } = new(StringComparer.Ordinal);
    /// <summary>The attributes a type has where a part of it is declared, as `Type:Name`: they are not written again.</summary>
    public HashSet<string> Attributes { get; } = new(StringComparer.Ordinal);
    /// <summary>The members of originals that are left to the generator, as it writes them too.</summary>
    public HashSet<string> LeftMembers { get; } = new(StringComparer.Ordinal);
    /// <summary>Those of them that are written because a source has them, whoever sees them, and their types.</summary>
    public HashSet<string> Declarations { get; } = new(StringComparer.Ordinal);
    public HashSet<string> DeclaredHere { get; } = new(StringComparer.Ordinal);

    /// <summary>The extension methods, by the type that has them.</summary>
    public HashSet<(string Type, string Name)> Extensions { get; } = [];

    public RuntimeKernelIndex Copy()
    {
        var copy = new RuntimeKernelIndex(_profile);
        foreach (var (from, to) in new[] { (DeclaredTypes, copy.DeclaredTypes), (LinkedTypes, copy.LinkedTypes), (ListedTypes, copy.ListedTypes), (ExplicitMembers, copy.ExplicitMembers), (TypesWithCtorParamCounts, copy.TypesWithCtorParamCounts), (Records, copy.Records), (Attributes, copy.Attributes), (LeftMembers, copy.LeftMembers), (Declarations, copy.Declarations), (DeclaredHere, copy.DeclaredHere) }) to.UnionWith(from);
        copy.Extensions.UnionWith(Extensions);
        return copy;
    }

    public static RuntimeKernelIndex ScanDirectory(string runtimeDir, ProjectionProfile? profile = null, params string[] preprocessorSymbols)
    {
        var idx = new RuntimeKernelIndex(profile);
        if (!Directory.Exists(runtimeDir))
            return idx;

        foreach (var file in Directory.GetFiles(runtimeDir, "*.cs", SearchOption.AllDirectories))
            idx.Add(file, mapToSource: profile is not null, preprocessorSymbols);
        return idx;
    }

    public void Add(string file, params string[] preprocessorSymbols)
        => Add(file, mapToSource: _profile is not null, preprocessorSymbols);

    public void Add(string file, bool mapToSource, params string[] preprocessorSymbols)
        => Add(CSharpSyntaxTree.ParseText(File.ReadAllText(file), new CSharpParseOptions(preprocessorSymbols: preprocessorSymbols)).GetCompilationUnitRoot(), mapToSource);

    public void Add(CompilationUnitSyntax unit, bool mapToSource = false)
        => WalkNode(unit, "", this, mapToSource ? _profile : null);

    private static string MapType(string full, ProjectionProfile? profile)
        => profile is null ? full : profile.MapTypeNameToSource(full);

    private static string MapKey(string key, ProjectionProfile? profile)
        => profile is null ? key : profile.MapTypeKeyToSource(key);

    private static string MapIdent(string ident, ProjectionProfile? profile)
        => profile is null ? ident : profile.MapApiIdentToSource(ident);

    private static void WalkNode(SyntaxNode node, string ns, RuntimeKernelIndex idx, ProjectionProfile? profile)
    {
        switch (node)
        {
            case CompilationUnitSyntax cu:
                foreach (var m in cu.Members) WalkNode(m, ns, idx, profile);
                break;
            case BaseNamespaceDeclarationSyntax nsd:
                var nextNs = string.IsNullOrEmpty(ns) ? nsd.Name.ToString() : $"{ns}.{nsd.Name}";
                foreach (var m in nsd.Members) WalkNode(m, nextNs, idx, profile);
                break;
            case TypeDeclarationSyntax tds:
                IndexType(tds, ns, idx, profile);
                break;
            case EnumDeclarationSyntax eds:
                var enumFull = MapType(Qualify(ns, eds.Identifier.Text), profile);
                idx.DeclaredTypes.Add(enumFull);
                foreach (var value in eds.Members) idx.ExplicitMembers.Add($"{enumFull}::V:{MapIdent(value.Identifier.Text, profile)}");
                break;
            case DelegateDeclarationSyntax dds:
                var dArity = dds.TypeParameterList?.Parameters.Count ?? 0;
                var dName = dArity > 0 ? $"{dds.Identifier.Text}`{dArity}" : dds.Identifier.Text;
                idx.DeclaredTypes.Add(MapType(Qualify(ns, dName), profile));
                break;
        }
    }

    /// <summary>Leaves a member of a source to the generator.</summary>
    internal void Leave(MemberDeclarationSyntax member, string type)
    {
        LeftMembers.UnionWith(Keys(member, type));
        Declarations.UnionWith(Keys(member, type));
        DeclaredHere.Add(type);
    }

    /// <summary>Whether the source generator of the functions of a library writes the interface of a class.</summary>
    internal static bool HasInterface(TypeDeclarationSyntax tds)
        => tds.Members.SelectMany(static member => member.AttributeLists).SelectMany(static list => list.Attributes).Any(static one => one.ArgumentList?.Arguments.Any(static a => a.NameEquals?.Name.Identifier.Text == "GenerateInterface") == true);

    internal void AddInterface(string type)
    {
        var name = type.Insert(type.LastIndexOf('.') + 1, "I");
        DeclaredTypes.Add(name);
        LinkedTypes.Add(name);
    }

    internal void AddAttributes(string type, TypeDeclarationSyntax part, ProjectionProfile? profile = null)
        => Attributes.UnionWith(part.AttributeLists.SelectMany(static list => list.Attributes).Select(one => $"{type}:{MapIdent(one.Name.ToString().Split('.', ':')[^1].Replace("Attribute", ""), profile)}"));

    private static void IndexType(TypeDeclarationSyntax tds, string prefix, RuntimeKernelIndex idx, ProjectionProfile? profile)
    {
        var arity = tds.TypeParameterList?.Parameters.Count ?? 0;
        var name = arity > 0 ? $"{tds.Identifier.Text}`{arity}" : tds.Identifier.Text;
        var rawFull = string.IsNullOrEmpty(prefix) ? name : (tds.Parent is TypeDeclarationSyntax ? $"{prefix}+{name}" : $"{prefix}.{name}");
        var full = MapType(rawFull, profile);
        idx.DeclaredTypes.Add(full);
        idx.AddAttributes(full, tds, profile);
        if (tds.ParameterList is { Parameters: var first })
        {
            var types = string.Join(",", first.Select(static p => NormalizeType(p.Type?.ToString() ?? "")));
            idx.ExplicitMembers.Add(MapKey($"{full}::.ctor({types})", profile));
            if (tds is RecordDeclarationSyntax) idx.ExplicitMembers.UnionWith([.. first.Select(p => MapKey($"{full}::P:{p.Identifier.Text}", profile)), MapKey($"{full}::M:Deconstruct`0({types})", profile), $"{full}::M_ANY:Deconstruct`0({first.Count})"]);
        }
        if (tds is RecordDeclarationSyntax) idx.Records.Add(full);
        if (!tds.Modifiers.Any(SyntaxKind.PartialKeyword))
        {
            idx.LinkedTypes.Add(full);
            idx.ListedTypes.Add(full);
        }
        if (HasInterface(tds)) idx.AddInterface(full);

        foreach (var member in tds.Members)
        {
            switch (member)
            {
                case TypeDeclarationSyntax nested:
                    IndexType(nested, rawFull, idx, profile);
                    break;
                case EnumDeclarationSyntax nestedEnum:
                    idx.DeclaredTypes.Add(MapType($"{rawFull}+{nestedEnum.Identifier.Text}", profile));
                    break;
                case DelegateDeclarationSyntax nestedDel:
                    var da = nestedDel.TypeParameterList?.Parameters.Count ?? 0;
                    idx.DeclaredTypes.Add(MapType($"{rawFull}+{(da > 0 ? $"{nestedDel.Identifier.Text}`{da}" : nestedDel.Identifier.Text)}", profile));
                    break;
                case ConstructorDeclarationSyntax ctor when !ctor.Modifiers.Any(SyntaxKind.StaticKeyword):
                    idx.TypesWithCtorParamCounts.Add($"{full}::{ctor.ParameterList.Parameters.Count}");
                    goto default;
                default:
                    if (member is MethodDeclarationSyntax { ParameterList.Parameters: [{ Modifiers: var of }, ..], Identifier.Text: var method } && of.Any(SyntaxKind.ThisKeyword))
                        idx.Extensions.Add((full, MapIdent(method, profile)));
                    foreach (var key in Keys(member, full)) idx.ExplicitMembers.Add(MapKey(key, profile));
                    break;
            }
        }
    }

    /// <summary>The names a member of the type <paramref name="full"/> is known by, the exact one first.</summary>
    internal static IEnumerable<string> Keys(MemberDeclarationSyntax member, string full)
    {
        string Types(IEnumerable<ParameterSyntax> parameters) => string.Join(",", parameters.Select(static p => NormalizeType(p.Type?.ToString() ?? "")));
        switch (member)
        {
            case ConstructorDeclarationSyntax ctor when !ctor.Modifiers.Any(SyntaxKind.StaticKeyword):
                var cp = ctor.ParameterList.Parameters;
                return [$"{full}::.ctor({Types(cp)})", $"{full}::.ctor({cp.Count})"];
            case DestructorDeclarationSyntax:
                return [$"{full}::M:Finalize`0()"];
            case PropertyDeclarationSyntax prop:
                return [prop.ExplicitInterfaceSpecifier is { } of ? $"{full}::EXPLICIT:P:{NormalizeType(of.Name.ToString())}.{prop.Identifier.Text}" : $"{full}::P:{prop.Identifier.Text}"];
            case IndexerDeclarationSyntax indexer:
                var ip = indexer.ParameterList.Parameters;
                return indexer.ExplicitInterfaceSpecifier is { } from ? [$"{full}::EXPLICIT:I:{NormalizeType(from.Name.ToString())}.{ip.Count}"] : [$"{full}::I:{Types(ip)}", $"{full}::I:{ip.Count}"];
            case FieldDeclarationSyntax field:
                return field.Declaration.Variables.Select(v => $"{full}::F:{v.Identifier.Text}");
            case EventFieldDeclarationSyntax evf:
                return evf.Declaration.Variables.Select(v => $"{full}::E:{v.Identifier.Text}");
            case EventDeclarationSyntax ev:
                return [ev.ExplicitInterfaceSpecifier is { } by ? $"{full}::EXPLICIT:E:{NormalizeType(by.Name.ToString())}.{ev.Identifier.Text}" : $"{full}::E:{ev.Identifier.Text}", $"{full}::ACCESSORS:{ev.Identifier.Text}"];
            case MethodDeclarationSyntax m:
                var ma = m.TypeParameterList?.Parameters.Count ?? 0;
                var mp = m.ParameterList.Parameters;
                return m.ExplicitInterfaceSpecifier is { } type ? [$"{full}::EXPLICIT:M:{NormalizeType(type.Name.ToString())}.{m.Identifier.Text}`{ma}({mp.Count})"]
                    : [$"{full}::M:{m.Identifier.Text}`{ma}({Types(mp)})", $"{full}::M_ANY:{m.Identifier.Text}`{ma}({mp.Count})"];
            case OperatorDeclarationSyntax op:
                return [$"{full}::OP:{op.OperatorToken.Text}({Types(op.ParameterList.Parameters)})"];
            case ConversionOperatorDeclarationSyntax conv:
                var kind = conv.ImplicitOrExplicitKeyword.IsKind(SyntaxKind.ImplicitKeyword) ? "op_Implicit" : "op_Explicit";
                return [$"{full}::CONV:{kind}:{NormalizeType(conv.Type.ToString())}({NormalizeType(conv.ParameterList.Parameters.FirstOrDefault()?.Type?.ToString() ?? "")})"];
            default:
                return [];
        }
    }

    public static string NormalizeType(string t)
    {
        t = t.Replace("global::", "", StringComparison.Ordinal).Replace("?", "", StringComparison.Ordinal).Trim();
        var lt = t.IndexOf('<');
        if (lt >= 0)
        {
            var outer = SimpleName(t[..lt]);
            var inner = t[(lt + 1)..^1];
            if (outer == "Nullable")
                return NormalizeType(inner);
            return $"{outer}<{string.Join(",", SplitArgs(inner).Select(NormalizeType))}>";
        }
        if (t.EndsWith("[]", StringComparison.Ordinal))
            return NormalizeType(t[..^2]) + "[]";
        return SimpleName(t);
    }

    private static string SimpleName(string name)
    {
        var dot = name.LastIndexOf('.');
        var s = dot >= 0 ? name[(dot + 1)..] : name;
        return s switch
        {
            "Int32" => "int",
            "Int64" => "long",
            "UInt32" => "uint",
            "UInt64" => "ulong",
            "Int16" => "short",
            "UInt16" => "ushort",
            "Byte" => "byte",
            "SByte" => "sbyte",
            "Single" => "float",
            "Double" => "double",
            "Decimal" => "decimal",
            "Boolean" => "bool",
            "String" => "string",
            "Object" => "object",
            "Char" => "char",
            "Void" => "void",
            "IntPtr" => "nint",
            "UIntPtr" => "nuint",
            _ => s,
        };
    }

    private static List<string> SplitArgs(string s)
    {
        var res = new List<string>();
        int depth = 0, start = 0;
        for (int i = 0; i < s.Length; i++)
        {
            if (s[i] == '<') depth++;
            else if (s[i] == '>') depth--;
            else if (s[i] == ',' && depth == 0)
            {
                res.Add(s[start..i]);
                start = i + 1;
            }
        }
        res.Add(s[start..]);
        return res;
    }

    private static string Qualify(string ns, string name) => string.IsNullOrEmpty(ns) ? name : $"{ns}.{name}";
}
