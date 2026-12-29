using System.Reflection;
using System.Text.RegularExpressions;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.CSharp.Syntax;

namespace FerroUI.DotNet.Generator;

/// <summary>
/// Writes what the generated classes register as what it is: <c>Register&lt;TextBox, bool&gt;("AcceptsReturn")</c> becomes a call without type arguments,
/// <c>FerroProperty.Own(typeof(StyledProperty&lt;bool&gt;), typeof(TextBox), "AcceptsReturn", 0x212103u)</c>. Every type of values has more than ten methods
/// that make a property and its metadata, and .NET compiles them for each of the forty types a window uses. The number has what is known now and was found out at
/// the start: the kind of the values in the slots of FerroUI, whether an enumeration is the same there, the binding mode and the marks (<c>FerroProperty._says</c>).
/// </summary>
internal sealed partial class DeclaredProperties(string kinds, Func<string, Type?> find, Func<Type, bool> isSame, Func<Type, string> format, ProjectionProfile? profile = null)
{
    private string Root => $"global::{(profile ?? ProjectionProfile.Current).Source.PropertyFullName}";
    private const BindingFlags All = BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Static | BindingFlags.DeclaredOnly;
    private const uint Inherits = 1 << 8, Direct = 4 << 8, SameEnumeration = 16 << 8, Shared = 32 << 8, ValidatesData = 1 << 19, Attached = 1 << 20, There = 1 << 21, NoDefault = 1 << 22;

    /// <summary>The kinds <c>ValueKind</c> has for types, whose names it writes as seen from the namespace of the original.</summary>
    private readonly Dictionary<string, uint> _kinds = KindOf().Matches(kinds).ToDictionary(static one => one.Groups[1].Value, static one => uint.Parse(one.Groups[2].Value));

    [GeneratedRegex(@"typeof\(TValue\) == typeof\(([\w.?]+)\) \? (\d+)u")] private static partial Regex KindOf();

    /// <summary>The code with its registrations in that form.</summary>
    public string Write(string code)
    {
        var root = CSharpSyntaxTree.ParseText(code).GetRoot();
        var changes = new List<(int Start, int End, string Text)>();
        foreach (var call in root.DescendantNodes().OfType<InvocationExpressionSyntax>())
        {
            // Some go through a call that has FerroUI follow the property, and that one gives back.
            var given = call.Parent is ArgumentSyntax { Parent.Parent: InvocationExpressionSyntax { Parent: EqualsValueClauseSyntax } around } ? around.Parent : call.Parent;
            var text = given switch
            {
                EqualsValueClauseSyntax { Parent: VariableDeclaratorSyntax { Parent: VariableDeclarationSyntax { Parent: FieldDeclarationSyntax } all } of } => Made(call, FieldOf(of.Identifier.Text, of), all.Type.ToString()),
                // The type a field is read with says nothing of what may be null.
                AssignmentExpressionSyntax { Left: IdentifierNameSyntax of, Parent: ExpressionStatementSyntax } => Made(call, FieldOf(of.Identifier.Text, of), null) is { } made ? $"({made})!" : null,
                ExpressionStatementSyntax => Overridden(call),
                _ => null,
            };
            if (text != null) changes.Add((call.SpanStart, call.Span.End, text));
        }
        var written = new System.Text.StringBuilder(code.Length);
        int at = 0;
        foreach (var (start, end, text) in changes)
        {
            written.Append(code, at, start - at).Append(text);
            at = end;
        }
        return written.Append(code, at, code.Length - at).ToString();
    }

    private FieldInfo? FieldOf(string name, SyntaxNode at)
    {
        var classes = at.Ancestors().OfType<TypeDeclarationSyntax>().Reverse().Select(static one => one.Identifier.Text + (one.TypeParameterList is { } many ? $"`{many.Parameters.Count}" : ""));
        return find($"{at.Ancestors().OfType<BaseNamespaceDeclarationSyntax>().First().Name}.{string.Join("+", classes)}")?.GetField(name, All);
    }

    /// <summary>The property of a field, whose type is <paramref name="declared"/> as it is written; null for what is no registration.</summary>
    private string? Made(InvocationExpressionSyntax call, FieldInfo? field, string? declared)
    {
        if (field?.FieldType is not { IsGenericType: true } type) return null;
        declared ??= format(type);
        bool isThere = call.Expression is MemberAccessExpressionSyntax { Name.Identifier.Text: "InFerro" };
        if (isThere) call = (InvocationExpressionSyntax)((MemberAccessExpressionSyntax)call.Expression).Expression;
        if (call.Expression is not MemberAccessExpressionSyntax { Name: GenericNameSyntax method } access) return null;
        var (values, given) = (type.GetGenericArguments()[^1], new Given(call));
        var (owner, name) = (method.TypeArgumentList.Arguments[0].ToString(), given.At(0));
        bool isRoot = access.Expression.ToString() == Root;
        uint says = Says(values, given, isRoot ? 1u : 0);
        switch (method.Identifier.Text)
        {
            case "Register" when isRoot:
                return Own("StyledProperty", says | Kind(values), given["defaultValue"], Cast($"global::System.Func<{format(values)}, bool>", given["validate"]));
            case "RegisterAttached" when isRoot:
                // A class without objects is no argument of a type.
                if (method.TypeArgumentList.Arguments.Count == 2) owner = ((TypeOfExpressionSyntax)SyntaxFactory.ParseExpression(given.At(1)!)).Type.ToString();
                return Own("AttachedProperty", says | Kind(values) | Attached, given["defaultValue"], Cast($"global::System.Func<{format(values)}, bool>", given["validate"]));
            case "RegisterDirect" when isRoot:
                return Own($"DirectProperty<{format(type.GetGenericArguments()[0])}, ", says | Direct | (isThere ? There : 0), given["unsetValue"], Cast($"global::System.Func<{owner}, {format(values)}>", given.At(1)),
                    given.At(2) is null or "null" ? null : Cast($"global::System.Action<{owner}, {format(values)}>", given.At(2)));
            case "AddOwner" when !isRoot && type.Name is "StyledProperty`1" or "AttachedProperty`1":
                var added = $"({declared}){access.Expression}.OwnedBy(typeof({owner})";
                if (name is null) return added + ")";
                var metadata = new Given((BaseObjectCreationExpressionSyntax)SyntaxFactory.ParseExpression(name));
                var value = metadata.At(0) is { } optional ? new Given((BaseObjectCreationExpressionSyntax)SyntaxFactory.ParseExpression(optional)).At(0) : null;
                return $"{added}, 0x{Says(values, metadata, 0) & ~(Inherits | Shared | SameEnumeration) | (value is null ? NoDefault : 0) | OwnMark:X}u{Boxed(values, value, ", ")})";
        }
        return null;

        string Own(string kind, uint bits, string? value, string? first, string? second = null)
            => $"({declared}){Root}.Own(typeof(global::{(profile ?? ProjectionProfile.Current).Source.RootNamespace}.{kind}{(kind.EndsWith(' ') ? "" : "<")}{format(values)}>), typeof({owner}), {name}, 0x{bits | OwnMark:X}u{Boxed(values, value, ", value: ")}{(first is null ? "" : $", first: {first}")}{(second is null ? "" : $", second: {second}")})";
    }

    /// <summary>The number is never 0: that is the one of a property somebody else registers.</summary>
    private const uint OwnMark = 1u << 31;

    /// <summary>Another default of a class: <c>Property.OverrideDefaultValue(typeof(Class), value)</c>.</summary>
    private string? Overridden(InvocationExpressionSyntax call)
    {
        if (call.Expression is not MemberAccessExpressionSyntax { Name: IdentifierNameSyntax { Identifier.Text: "OverrideDefaultValue" }, Expression: MemberAccessExpressionSyntax of }) return null;
        var values = find(of.Expression.ToString().Replace("global::", ""))?.GetField(of.Name.Identifier.Text, All)?.FieldType.GetGenericArguments()[^1];
        var given = new Given(call);
        return values is null ? null : $"{of}.HasIn({given.At(0)}, 0x{OwnMark:X}u{Boxed(values, given.At(1), ", ")})";
    }

    /// <summary>The value as an object of the type of the values, where it is not the one of the type.</summary>
    private string Boxed(Type values, string? value, string before) => value is null ? before == ", " ? ", null" : "" : $"{before}({format(values)})({value})";
    private static string? Cast(string type, string? value) => value is null ? null : $"({type})({value})";

    /// <summary>What FerroUI and the metadata of the property have to know.</summary>
    private uint Says(Type values, Given given, uint mode)
    {
        // What may be an element is none FerroUI keeps for a style.
        bool inherits = given["inherits"] == "true", isShared = inherits || values.FullName != "System.Object" && !IsVisual(values);
        mode = given["defaultBindingMode"]?.Split('.')[^1] switch { null => mode, "OneWay" => 1, "TwoWay" => 2, "OneTime" => 3, "OneWayToSource" => 4, _ => 0 };
        return (inherits ? Inherits : 0) | (isShared ? Shared : 0) | (values.IsEnum && isSame(values) ? SameEnumeration : 0) | mode << 16 | (given["enableDataValidation"] == "true" ? ValidatesData : 0);
    }

    private static bool IsVisual(Type? type) => type != null && (type.FullName == ProjectionProfile.Current.Source.Namespace("Visual") || IsVisual(type.BaseType));

    /// <summary>What <c>ValueKind</c> has for a type: an object where both sides know no form of the values.</summary>
    private uint Kind(Type values)
    {
        if (!values.IsValueType) return 13;
        bool isMaybe = values.IsGenericType && values.GetGenericTypeDefinition().FullName == "System.Nullable`1";
        var name = format(isMaybe ? values.GetGenericArguments()[0] : values).Replace($"global::{(profile ?? ProjectionProfile.Current).Source.RootNamespace}.", "").Replace("global::System.", "") + (isMaybe ? "?" : "");
        return _kinds.TryGetValue(name, out uint kind) ? kind : name == "Controls.GridLength" ? 18u : values.IsEnum || name == "long" ? 12u : 13u;
    }

    /// <summary>The arguments of a call, by place or by name.</summary>
    private sealed class Given(SeparatedSyntaxList<ArgumentSyntax> all)
    {
        public Given(InvocationExpressionSyntax call) : this(call.ArgumentList.Arguments) { }
        public Given(BaseObjectCreationExpressionSyntax made) : this(made.ArgumentList!.Arguments) { }

        public string? At(int place) => place < all.Count && all[place].NameColon is null ? all[place].Expression.ToString() : null;
        public string? this[string name] => all.FirstOrDefault(one => one.NameColon?.Name.Identifier.Text == name)?.Expression.ToString();
    }
}
