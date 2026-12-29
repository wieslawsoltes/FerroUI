using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.CSharp.Syntax;

namespace FerroUI.DotNet.Generator;

/// <summary>Reports which handwritten runtime members are also producible by the generator.</summary>
internal sealed class ByHand
{
    private readonly record struct Member(string Place, int Lines, string[] Keys);

    private readonly List<Member> _members = [];
    private readonly HashSet<string> _types = new(StringComparer.Ordinal);

    public ByHand(string directory, ProjectionProfile? profile = null)
    {
        foreach (var file in (Directory.Exists(directory) ? Directory.GetFiles(directory, "*.cs", SearchOption.AllDirectories) : []).Where(static file => !file.EndsWith(".g.cs", StringComparison.Ordinal)).Order(StringComparer.Ordinal))
            foreach (var (type, rawName, member) in Members(File.ReadAllText(file)))
            {
                var name = profile is null ? rawName : profile.MapTypeNameToSource(rawName);
                if (!type.Modifiers.Any(SyntaxKind.PartialKeyword)) _types.Add(name);
                var place = member.SyntaxTree.GetLineSpan(member.Span);
                var keys = RuntimeKernelIndex.Keys(member, name).Select(k => profile is null ? k : profile.MapTypeKeyToSource(k)).ToArray();
                _members.Add(new($"{Path.GetFileName(file)}:{place.StartLinePosition.Line + 1}", place.EndLinePosition.Line - place.StartLinePosition.Line + 1, keys));
            }
    }

    public static void Write(string path, IEnumerable<IEnumerable<string>> reports)
    {
        Directory.CreateDirectory(Path.GetDirectoryName(path)!);
        try { File.WriteAllLines(path, reports.SelectMany(static one => one)); }
        catch (Exception e) { Console.WriteLine($"The list of the handwritten members ends early: {e}"); }
    }

    public RuntimeKernelIndex Without(RuntimeKernelIndex kernel)
    {
        var rest = kernel.Copy();
        rest.LinkedTypes.ExceptWith(_types);
        foreach (var key in _members.SelectMany(static member => member.Keys))
        {
            rest.ExplicitMembers.Remove(key);
            rest.TypesWithCtorParamCounts.Remove(key.Replace("::.ctor(", "::", StringComparison.Ordinal).TrimEnd(')'));
        }
        return rest;
    }

    public IEnumerable<string> Report(string assembly, string code, IEnumerable<string> guessed)
    {
        var written = new Dictionary<string, string>(StringComparer.Ordinal);
        foreach (var (_, name, member) in Members(code)) if (RuntimeKernelIndex.Keys(member, name).FirstOrDefault() is { } key) written.TryAdd(key, member.ToString());
        var guesses = guessed.Select(static one => one.Split(": ")[0]).Select(static one => one.Split('(')[0].Replace('\t', '.')).ToHashSet(StringComparer.Ordinal);
        foreach (var member in _members)
            if (member.Keys.FirstOrDefault() is { } key && written.TryGetValue(key, out var text))
            {
                var name = key.Replace("::EXPLICIT:", "::", StringComparison.Ordinal).Split('`', '(') is [var whole, ..] ? whole.Replace("::P:", ".", StringComparison.Ordinal).Replace("::M:", ".", StringComparison.Ordinal).Replace("::E:", ".", StringComparison.Ordinal) : key;
                yield return $"{assembly} {member.Place} {member.Lines} {(guesses.Contains(name) ? "guess" : "known")} {key}\n    {string.Join(" ", text.Split((char[]?)null, StringSplitOptions.RemoveEmptyEntries))}";
            }
    }

    private static IEnumerable<(TypeDeclarationSyntax Type, string Name, MemberDeclarationSyntax Member)> Members(string code)
        => CSharpSyntaxTree.ParseText(code).GetCompilationUnitRoot().DescendantNodes(static node => node is CompilationUnitSyntax or BaseNamespaceDeclarationSyntax or TypeDeclarationSyntax).OfType<TypeDeclarationSyntax>()
            .SelectMany(static type => type.Members.Where(static member => member is not BaseTypeDeclarationSyntax).Select(member => (type, NameOf(type), member)));

    private static string NameOf(TypeDeclarationSyntax type)
    {
        var name = type.TypeParameterList?.Parameters.Count is { } count and > 0 ? $"{type.Identifier.Text}`{count}" : type.Identifier.Text;
        if (type.Parent is TypeDeclarationSyntax outer) return $"{NameOf(outer)}+{name}";
        var spaces = type.Ancestors().OfType<BaseNamespaceDeclarationSyntax>().Select(static one => one.Name.ToString()).Reverse().ToArray();
        return spaces.Length == 0 ? name : $"{string.Join(".", spaces)}.{name}";
    }
}
