using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.CSharp.Syntax;

namespace FerroUI.Avalonia.Generator;

/// <summary>What the generator would write of the members that are written by hand. Each form it learns makes some of them needless, and nobody sees that, as it leaves
/// out what is there. The list is for those who take them out; nothing reads it.</summary>
internal sealed class ByHand
{
    private readonly record struct Member(string Place, int Lines, string[] Keys);

    private readonly List<Member> _members = [];
    private readonly HashSet<string> _types = new(StringComparer.Ordinal);

    /// <summary>Reads the handwritten files of an assembly.</summary>
    public ByHand(string directory)
    {
        foreach (var file in (Directory.Exists(directory) ? Directory.GetFiles(directory, "*.cs", SearchOption.AllDirectories) : []).Where(static file => !file.EndsWith(".g.cs", StringComparison.Ordinal)).Order(StringComparer.Ordinal))
            foreach (var (type, name, member) in Members(File.ReadAllText(file)))
            {
                if (!type.Modifiers.Any(SyntaxKind.PartialKeyword)) _types.Add(name);
                var place = member.SyntaxTree.GetLineSpan(member.Span);
                _members.Add(new($"{Path.GetFileName(file)}:{place.StartLinePosition.Line + 1}", place.EndLinePosition.Line - place.StartLinePosition.Line + 1, [.. RuntimeKernelIndex.Keys(member, name)]));
            }
    }

    /// <summary>Writes the list of all assemblies. It is made after everything else, and nothing depends on it.</summary>
    public static void Write(string path, IEnumerable<IEnumerable<string>> reports)
    {
        Directory.CreateDirectory(Path.GetDirectoryName(path)!);
        try { File.WriteAllLines(path, reports.SelectMany(static one => one)); }
        catch (Exception e) { Console.WriteLine($"The list of the handwritten members ends early: {e}"); }
    }

    /// <summary>What is there without them.</summary>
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

    /// <summary>The members among them that are in some code, with what they are there, and whether that is a guess.</summary>
    public IEnumerable<string> Report(string assembly, string code, IEnumerable<string> guessed)
    {
        var written = new Dictionary<string, string>(StringComparer.Ordinal);
        foreach (var (_, name, member) in Members(code)) if (RuntimeKernelIndex.Keys(member, name).FirstOrDefault() is { } key) written.TryAdd(key, member.ToString());
        // `Type\tMember(types)`, `Type\tInterface.Member(types)` or `Type.Member(types): why`.
        var guesses = guessed.Select(static one => one.Split(": ")[0]).Select(static one => one.Split('(')[0].Replace('\t', '.')).ToHashSet(StringComparer.Ordinal);
        foreach (var member in _members)
            if (member.Keys.FirstOrDefault() is { } key && written.TryGetValue(key, out var text))
            {
                var name = key.Replace("::EXPLICIT:", "::", StringComparison.Ordinal).Split('`', '(') is [var whole, ..] ? whole.Replace("::P:", ".", StringComparison.Ordinal).Replace("::M:", ".", StringComparison.Ordinal).Replace("::E:", ".", StringComparison.Ordinal) : key;
                yield return $"{assembly} {member.Place} {member.Lines} {(guesses.Contains(name) ? "guess" : "known")} {key}\n    {string.Join(" ", text.Split((char[]?)null, StringSplitOptions.RemoveEmptyEntries))}";
            }
    }

    /// <summary>The members of the types in some code, with the name of the type as in metadata.</summary>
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
