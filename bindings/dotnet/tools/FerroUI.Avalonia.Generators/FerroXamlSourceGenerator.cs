using System;
using System.Collections.Generic;
using System.Collections.Immutable;
using System.Text;
using System.Text.RegularExpressions;
using System.Xml.Linq;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.Text;

namespace FerroUI.Avalonia.Generators;

/// <summary>
/// Roslyn incremental source generator that reads `.axaml` and `.xaml` AdditionalFiles
/// and generates strongly-typed `x:Name` fields and `InitializeComponent()` methods
/// calling `AvaloniaXamlLoader.Load(this)` (zero-reflection name resolution, NativeAOT &amp; R2R clean).
/// </summary>
[Generator(LanguageNames.CSharp)]
public sealed class FerroXamlSourceGenerator : IIncrementalGenerator
{
    private static readonly XNamespace Xaml2006 = "http://schemas.microsoft.com/winfx/2006/xaml";

#pragma warning disable RS2008
    private static readonly DiagnosticDescriptor ParseErrorDiagnostic = new(
        id: "FERROXAML001",
        title: "Invalid XAML markup",
        messageFormat: "Failed to parse XAML file '{0}': {1}",
        category: "FerroUI.Avalonia.Generators",
        defaultSeverity: DiagnosticSeverity.Warning,
        isEnabledByDefault: true);
#pragma warning restore RS2008

    private static readonly HashSet<string> IsolatedNameScopeElements = new(StringComparer.Ordinal)
    {
        "DataTemplate",
        "ControlTemplate",
        "ItemsPanelTemplate",
        "TreeDataTemplate",
        "FuncDataTemplate",
        "Style",
        "ControlTheme",
        "ResourceDictionary",
    };

    private sealed class NamedElementInfo : IEquatable<NamedElementInfo>
    {
        public NamedElementInfo(string name, string localName, string nsUri)
        {
            Name = name;
            LocalName = localName;
            NsUri = nsUri;
        }
        public string Name { get; }
        public string LocalName { get; }
        public string NsUri { get; }

        public bool Equals(NamedElementInfo? other) =>
            other is not null
            && StringComparer.Ordinal.Equals(Name, other.Name)
            && StringComparer.Ordinal.Equals(LocalName, other.LocalName)
            && StringComparer.Ordinal.Equals(NsUri, other.NsUri);
        public override bool Equals(object? obj) => Equals(obj as NamedElementInfo);
        public override int GetHashCode() => (Name, LocalName, NsUri).GetHashCode();
    }

    private sealed class ParsedXamlModel : IEquatable<ParsedXamlModel>
    {
        public ParsedXamlModel(string filePath, string? xClass, string? parseError, ImmutableArray<NamedElementInfo> named)
        {
            FilePath = filePath;
            XClass = xClass;
            ParseError = parseError;
            Named = named;
        }
        public string FilePath { get; }
        public string? XClass { get; }
        public string? ParseError { get; }
        public ImmutableArray<NamedElementInfo> Named { get; }

        public bool Equals(ParsedXamlModel? other)
        {
            if (other is null) return false;
            if (!StringComparer.Ordinal.Equals(FilePath, other.FilePath)) return false;
            if (!StringComparer.Ordinal.Equals(XClass, other.XClass)) return false;
            if (!StringComparer.Ordinal.Equals(ParseError, other.ParseError)) return false;
            if (Named.Length != other.Named.Length) return false;
            for (int i = 0; i < Named.Length; i++)
                if (!Named[i].Equals(other.Named[i])) return false;
            return true;
        }
        public override bool Equals(object? obj) => Equals(obj as ParsedXamlModel);
        public override int GetHashCode() => (FilePath, XClass, ParseError, Named.Length).GetHashCode();
    }

    public void Initialize(IncrementalGeneratorInitializationContext context)
    {
        var parsedModels = context.AdditionalTextsProvider
            .Where(static f => f.Path.EndsWith(".axaml", StringComparison.OrdinalIgnoreCase)
                            || f.Path.EndsWith(".xaml", StringComparison.OrdinalIgnoreCase))
            .Select(static (file, ct) => ParseFile(file, ct))
            .Where(static m => m is not null);

        var combined = parsedModels.Combine(context.CompilationProvider);

        context.RegisterSourceOutput(combined, static (spc, pair) =>
        {
            var (model, compilation) = pair;
            if (model is null) return;

            if (model.ParseError is not null)
            {
                spc.ReportDiagnostic(Diagnostic.Create(ParseErrorDiagnostic, Location.None, model.FilePath, model.ParseError));
                return;
            }

            if (string.IsNullOrWhiteSpace(model.XClass)) return;

            var xClass = model.XClass!;
            var lastDot = xClass.LastIndexOf('.');
            var ns = lastDot > 0 ? xClass.Substring(0, lastDot).Trim() : "";
            var cls = (lastDot > 0 ? xClass.Substring(lastDot + 1) : xClass).Trim();
            if (!IsValidIdent(cls)) return;

            var existingSymbol = compilation.GetTypeByMetadataName(xClass);
            bool hasInitMethod = false;
            bool supportsNameScope = true;
            var existingFields = new HashSet<string>(StringComparer.Ordinal);
            if (existingSymbol is not null)
            {
                // A class that is not partial loads its markup itself.
                if (!IsPartial(existingSymbol, spc.CancellationToken)) return;
                supportsNameScope = ImplementsNameScopeHost(existingSymbol);
                foreach (var member in existingSymbol.GetMembers())
                {
                    if (member is IMethodSymbol m && m.Name == "InitializeComponent")
                        hasInitMethod = true;
                    if (member is IFieldSymbol f)
                        existingFields.Add(f.Name);
                    if (member is IPropertySymbol p)
                        existingFields.Add(p.Name);
                }
            }

            var resolvedNamed = new List<(string RawName, string EscapedName, string ClrType)>();
            if (supportsNameScope)
            {
                foreach (var item in model.Named)
                {
                    if (existingFields.Contains(item.Name)) continue;
                    var clrType = ResolveElementType(item.LocalName, item.NsUri, compilation);
                    resolvedNamed.Add((item.Name, EscapeIdent(item.Name), clrType));
                }
            }

            var sb = new StringBuilder(2048);
            sb.AppendLine("// <auto-generated/>");
            sb.AppendLine("#nullable disable");
            if (!string.IsNullOrEmpty(ns))
            {
                sb.AppendLine($"namespace {ns}");
                sb.AppendLine("{");
            }
            var ind = string.IsNullOrEmpty(ns) ? "" : "    ";
            sb.AppendLine($"{ind}partial class {EscapeIdent(cls)}");
            sb.AppendLine($"{ind}{{");
            foreach (var (_, escaped, clrType) in resolvedNamed)
            {
                sb.AppendLine($"{ind}    internal {clrType} {escaped};");
            }
            if (!hasInitMethod)
            {
                sb.AppendLine($"{ind}    public void InitializeComponent(bool loadXaml = true)");
                sb.AppendLine($"{ind}    {{");
                sb.AppendLine($"{ind}        if (loadXaml) global::Avalonia.Markup.Xaml.AvaloniaXamlLoader.Load(this);");
                foreach (var (rawName, escaped, clrType) in resolvedNamed)
                {
                    sb.AppendLine($"{ind}        {escaped} = global::Avalonia.Controls.NameScopeExtensions.Find<{clrType}>(this, \"{rawName}\");");
                }
                sb.AppendLine($"{ind}    }}");
            }
            sb.AppendLine($"{ind}}}");
            if (!string.IsNullOrEmpty(ns))
                sb.AppendLine("}");

            var hash = ComputeShortHash(model.FilePath);
            var hint = $"{Regex.Replace(xClass, @"[^A-Za-z0-9_.]", "_")}_{hash}.xaml.g.cs";
            spc.AddSource(hint, SourceText.From(sb.ToString(), Encoding.UTF8));
        });
    }

    private static bool IsPartial(INamedTypeSymbol type, System.Threading.CancellationToken ct)
    {
        foreach (var reference in type.DeclaringSyntaxReferences)
            if (reference.GetSyntax(ct) is Microsoft.CodeAnalysis.CSharp.Syntax.TypeDeclarationSyntax declaration && !declaration.Modifiers.Any(SyntaxKind.PartialKeyword))
                return false;
        return true;
    }

    private static ParsedXamlModel? ParseFile(AdditionalText file, System.Threading.CancellationToken ct)
    {
        var text = file.GetText(ct)?.ToString();
        if (string.IsNullOrWhiteSpace(text)) return null;

        XDocument doc;
        try
        {
            doc = XDocument.Parse(text!, LoadOptions.None);
        }
        catch (Exception ex)
        {
            return new ParsedXamlModel(file.Path, null, ex.Message, ImmutableArray<NamedElementInfo>.Empty);
        }

        var root = doc.Root;
        if (root is null) return null;

        var xClass = root.Attribute(Xaml2006 + "Class")?.Value?.Trim();
        if (string.IsNullOrWhiteSpace(xClass)) return null;

        var builder = ImmutableArray.CreateBuilder<NamedElementInfo>();
        var seenNames = new HashSet<string>(StringComparer.Ordinal);
        CollectNamedElements(root, builder, seenNames);
        return new ParsedXamlModel(file.Path, xClass, null, builder.ToImmutable());
    }

    private static void CollectNamedElements(
        XElement parent,
        ImmutableArray<NamedElementInfo>.Builder builder,
        HashSet<string> seenNames)
    {
        foreach (var child in parent.Elements())
        {
            var local = child.Name.LocalName;
            // Skip isolated template/style/resource name scopes so inner x:Names don't leak into root code-behind.
            if (IsolatedNameScopeElements.Contains(local))
                continue;

            var nameAttr = child.Attribute(Xaml2006 + "Name") ?? child.Attribute("Name");
            if (nameAttr is not null && !local.Contains("."))
            {
                var n = nameAttr.Value.Trim();
                if (IsValidIdent(n) && seenNames.Add(n))
                    builder.Add(new NamedElementInfo(n, local, child.Name.NamespaceName));
            }

            CollectNamedElements(child, builder, seenNames);
        }
    }

    private static bool ImplementsNameScopeHost(INamedTypeSymbol symbol)
    {
        foreach (var iface in symbol.AllInterfaces)
        {
            var full = iface.ToDisplayString();
            if (full == "Avalonia.LogicalTree.ILogical" || full == "Avalonia.Controls.INameScope")
                return true;
        }
        for (var cur = symbol; cur is not null; cur = cur.BaseType)
        {
            var full = cur.ToDisplayString();
            if (full == "Avalonia.Controls.Control" || full == "Avalonia.StyledElement")
                return true;
        }
        return false;
    }

    private static string ResolveElementType(string local, string nsUri, Compilation compilation)
    {
        if (nsUri.StartsWith("using:", StringComparison.Ordinal))
        {
            var clrNs = nsUri.Substring("using:".Length).Trim();
            return string.IsNullOrEmpty(clrNs) ? $"global::{local}" : $"global::{clrNs}.{local}";
        }
        if (nsUri.StartsWith("clr-namespace:", StringComparison.Ordinal))
        {
            var rest = nsUri.Substring("clr-namespace:".Length);
            var semi = rest.IndexOf(';');
            var clrNs = (semi >= 0 ? rest.Substring(0, semi) : rest).Trim();
            return string.IsNullOrEmpty(clrNs) ? $"global::{local}" : $"global::{clrNs}.{local}";
        }
        string[] candidateNamespaces =
        [
            "Avalonia.Controls",
            "Avalonia.Controls.Primitives",
            "Avalonia.Controls.Shapes",
            "Avalonia.Controls.Documents",
            "Avalonia.Controls.Presenters",
            "Avalonia.Controls.Chrome",
            "Avalonia.Controls.Notifications",
            "Avalonia.Layout",
            "Avalonia.Media",
            "Avalonia",
        ];
        foreach (var cand in candidateNamespaces)
        {
            if (compilation.GetTypeByMetadataName($"{cand}.{local}") is not null)
                return $"global::{cand}.{local}";
        }
        return "global::Avalonia.Controls.Control";
    }

    private static string EscapeIdent(string ident)
        => SyntaxFacts.GetKeywordKind(ident) != SyntaxKind.None ? "@" + ident : ident;

    private static string ComputeShortHash(string input)
    {
        unchecked
        {
            uint hash = 2166136261u;
            foreach (char c in input)
            {
                hash ^= c;
                hash *= 16777619u;
            }
            return hash.ToString("x8");
        }
    }

    private static bool IsValidIdent(string s)
    {
        if (string.IsNullOrEmpty(s)) return false;
        if (!(char.IsLetter(s[0]) || s[0] == '_')) return false;
        for (int i = 1; i < s.Length; i++)
            if (!(char.IsLetterOrDigit(s[i]) || s[i] == '_')) return false;
        return true;
    }
}
