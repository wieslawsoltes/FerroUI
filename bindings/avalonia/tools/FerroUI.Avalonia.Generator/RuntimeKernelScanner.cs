using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.CSharp.Syntax;

namespace FerroUI.Avalonia.Generator;

/// <summary>
/// Scans handcrafted `Runtime/*.cs` files in each assembly project using Roslyn so the
/// generator cleanly merges via `partial` types and skips ONLY members already implemented
/// in the FerroUI Runtime Kernel.
/// </summary>
internal sealed class RuntimeKernelIndex
{
    public HashSet<string> DeclaredTypes { get; } = new(StringComparer.Ordinal);
    /// <summary>The types of linked upstream files: they are whole, and nothing is generated for them.</summary>
    public HashSet<string> LinkedTypes { get; } = new(StringComparer.Ordinal);
    public HashSet<string> ExplicitMembers { get; } = new(StringComparer.Ordinal);
    public HashSet<string> TypesWithCtorParamCounts { get; } = new(StringComparer.Ordinal);

    public static RuntimeKernelIndex ScanDirectory(string runtimeDir, params string[] preprocessorSymbols)
    {
        var idx = new RuntimeKernelIndex();
        if (!Directory.Exists(runtimeDir))
            return idx;

        foreach (var file in Directory.GetFiles(runtimeDir, "*.cs", SearchOption.AllDirectories)) idx.Add(file, preprocessorSymbols);
        return idx;
    }

    public void Add(string file, params string[] preprocessorSymbols)
        => WalkNode(CSharpSyntaxTree.ParseText(File.ReadAllText(file), new CSharpParseOptions(preprocessorSymbols: preprocessorSymbols)).GetCompilationUnitRoot(), "", this);

    private static void WalkNode(SyntaxNode node, string ns, RuntimeKernelIndex idx)
    {
        switch (node)
        {
            case CompilationUnitSyntax cu:
                foreach (var m in cu.Members) WalkNode(m, ns, idx);
                break;
            case BaseNamespaceDeclarationSyntax nsd:
                var nextNs = string.IsNullOrEmpty(ns) ? nsd.Name.ToString() : $"{ns}.{nsd.Name}";
                foreach (var m in nsd.Members) WalkNode(m, nextNs, idx);
                break;
            case TypeDeclarationSyntax tds:
                IndexType(tds, ns, idx);
                break;
            case EnumDeclarationSyntax eds:
                idx.DeclaredTypes.Add(Qualify(ns, eds.Identifier.Text));
                break;
            case DelegateDeclarationSyntax dds:
                var dArity = dds.TypeParameterList?.Parameters.Count ?? 0;
                var dName = dArity > 0 ? $"{dds.Identifier.Text}`{dArity}" : dds.Identifier.Text;
                idx.DeclaredTypes.Add(Qualify(ns, dName));
                break;
        }
    }

    private static void IndexType(TypeDeclarationSyntax tds, string prefix, RuntimeKernelIndex idx)
    {
        var arity = tds.TypeParameterList?.Parameters.Count ?? 0;
        var name = arity > 0 ? $"{tds.Identifier.Text}`{arity}" : tds.Identifier.Text;
        var full = string.IsNullOrEmpty(prefix) ? name : (tds.Parent is TypeDeclarationSyntax ? $"{prefix}+{name}" : $"{prefix}.{name}");
        idx.DeclaredTypes.Add(full);

        foreach (var member in tds.Members)
        {
            switch (member)
            {
                case TypeDeclarationSyntax nested:
                    IndexType(nested, full, idx);
                    break;
                case EnumDeclarationSyntax nestedEnum:
                    idx.DeclaredTypes.Add($"{full}+{nestedEnum.Identifier.Text}");
                    break;
                case DelegateDeclarationSyntax nestedDel:
                    var da = nestedDel.TypeParameterList?.Parameters.Count ?? 0;
                    idx.DeclaredTypes.Add($"{full}+{(da > 0 ? $"{nestedDel.Identifier.Text}`{da}" : nestedDel.Identifier.Text)}");
                    break;
                case ConstructorDeclarationSyntax ctor:
                    if (ctor.Modifiers.Any(m => m.IsKind(SyntaxKind.StaticKeyword))) break;
                    var cp = ctor.ParameterList.Parameters;
                    idx.ExplicitMembers.Add($"{full}::.ctor({cp.Count})");
                    idx.ExplicitMembers.Add($"{full}::.ctor({string.Join(",", cp.Select(p => NormalizeType(p.Type?.ToString() ?? "")))})");
                    idx.TypesWithCtorParamCounts.Add($"{full}::{cp.Count}");
                    break;
                case DestructorDeclarationSyntax:
                    idx.ExplicitMembers.Add($"{full}::M:Finalize`0()");
                    break;
                case PropertyDeclarationSyntax prop:
                    if (prop.ExplicitInterfaceSpecifier != null)
                        idx.ExplicitMembers.Add($"{full}::EXPLICIT:P:{NormalizeType(prop.ExplicitInterfaceSpecifier.Name.ToString())}.{prop.Identifier.Text}");
                    else
                        idx.ExplicitMembers.Add($"{full}::P:{prop.Identifier.Text}");
                    break;
                case IndexerDeclarationSyntax indexer:
                    if (indexer.ExplicitInterfaceSpecifier != null)
                    {
                        idx.ExplicitMembers.Add($"{full}::EXPLICIT:I:{NormalizeType(indexer.ExplicitInterfaceSpecifier.Name.ToString())}.{indexer.ParameterList.Parameters.Count}");
                    }
                    else
                    {
                        idx.ExplicitMembers.Add($"{full}::I:{indexer.ParameterList.Parameters.Count}");
                        idx.ExplicitMembers.Add($"{full}::I:{string.Join(",", indexer.ParameterList.Parameters.Select(p => NormalizeType(p.Type?.ToString() ?? "")))}");
                    }
                    break;
                case FieldDeclarationSyntax field:
                    foreach (var v in field.Declaration.Variables)
                        idx.ExplicitMembers.Add($"{full}::F:{v.Identifier.Text}");
                    break;
                case EventFieldDeclarationSyntax evf:
                    foreach (var v in evf.Declaration.Variables)
                        idx.ExplicitMembers.Add($"{full}::E:{v.Identifier.Text}");
                    break;
                case EventDeclarationSyntax ev:
                    if (ev.ExplicitInterfaceSpecifier != null)
                        idx.ExplicitMembers.Add($"{full}::EXPLICIT:E:{NormalizeType(ev.ExplicitInterfaceSpecifier.Name.ToString())}.{ev.Identifier.Text}");
                    else
                        idx.ExplicitMembers.Add($"{full}::E:{ev.Identifier.Text}");
                    break;
                case MethodDeclarationSyntax m:
                    var ma = m.TypeParameterList?.Parameters.Count ?? 0;
                    var mp = m.ParameterList.Parameters;
                    if (m.ExplicitInterfaceSpecifier != null)
                    {
                        idx.ExplicitMembers.Add($"{full}::EXPLICIT:M:{NormalizeType(m.ExplicitInterfaceSpecifier.Name.ToString())}.{m.Identifier.Text}`{ma}({mp.Count})");
                    }
                    else
                    {
                        idx.ExplicitMembers.Add($"{full}::M:{m.Identifier.Text}`{ma}({string.Join(",", mp.Select(p => NormalizeType(p.Type?.ToString() ?? "")))})");
                        idx.ExplicitMembers.Add($"{full}::M_ANY:{m.Identifier.Text}`{ma}({mp.Count})");
                    }
                    break;
                case OperatorDeclarationSyntax op:
                    idx.ExplicitMembers.Add($"{full}::OP:{op.OperatorToken.Text}({string.Join(",", op.ParameterList.Parameters.Select(p => NormalizeType(p.Type?.ToString() ?? "")))})");
                    break;
                case ConversionOperatorDeclarationSyntax conv:
                    var kind = conv.ImplicitOrExplicitKeyword.IsKind(SyntaxKind.ImplicitKeyword) ? "op_Implicit" : "op_Explicit";
                    idx.ExplicitMembers.Add($"{full}::CONV:{kind}:{NormalizeType(conv.Type.ToString())}({NormalizeType(conv.ParameterList.Parameters.FirstOrDefault()?.Type?.ToString() ?? "")})");
                    break;
            }
        }
    }

    public static string NormalizeType(string t)
    {
        t = t.Replace("global::", "", StringComparison.Ordinal).Replace("?", "", StringComparison.Ordinal).Trim();
        // Strip namespace prefixes for simple matching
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
