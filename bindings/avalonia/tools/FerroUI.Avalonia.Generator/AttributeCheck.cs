using System.Reflection;

namespace FerroUI.Avalonia.Generator;

/// <summary>
/// Compares the attributes markup and the compilers read on every public member with those of the assemblies the
/// package replaces. The generator copies them; on a member written by hand they are written by hand too, and
/// one that is missing shows only in an application (a property is no longer the content of its element).
/// </summary>
internal static class AttributeCheck
{
    /// <summary>Whether markup, a compiler or the library itself reads the attribute, as the number of a message.</summary>
    internal static bool IsCarried(string name) => IsChecked(name) && !IsIgnored(name);

    /// <summary>What is written beside that: what the compiler, an editor or the analyzers of an application read.</summary>
    internal static bool IsWritten(string name)
        => IsCarried(name) || IsIgnored(name) || name.StartsWith("System.Diagnostics.CodeAnalysis.", StringComparison.Ordinal) && !name.EndsWith("SuppressMessageAttribute", StringComparison.Ordinal)
            || name is "System.ObsoleteAttribute" or "System.ThreadStaticAttribute" or "System.Diagnostics.DebuggerDisplayAttribute" || name.StartsWith("System.ComponentModel.", StringComparison.Ordinal) && name.EndsWith("BrowsableAttribute", StringComparison.Ordinal)
            || name.StartsWith("System.Runtime.CompilerServices.", StringComparison.Ordinal) && (name.Contains(".Caller") || name.Contains(".InterpolatedStringHandler")
                || name is "System.Runtime.CompilerServices.InlineArrayAttribute" or "System.Runtime.CompilerServices.CollectionBuilderAttribute" or "System.Runtime.CompilerServices.OverloadResolutionPriorityAttribute");

    private static bool IsChecked(string name)
        => name.StartsWith("Avalonia.Metadata.", StringComparison.Ordinal) || name.StartsWith("Avalonia.Controls.Metadata.", StringComparison.Ordinal)
            || name is "System.ComponentModel.TypeConverterAttribute" or "Avalonia.Data.AssignBindingAttribute" or "Avalonia.Controls.ResolveByNameAttribute"
                or "System.Reflection.DefaultMemberAttribute" or "System.Diagnostics.CodeAnalysis.ExperimentalAttribute"
                or "Avalonia.Remote.Protocol.AvaloniaRemoteMessageGuidAttribute";

    private static bool IsIgnored(string name) => name is "Avalonia.Metadata.PrivateApiAttribute" or "Avalonia.Metadata.UnstableAttribute" or "Avalonia.Metadata.NotClientImplementableAttribute";

    public static int Run(Assembly official, Assembly ours)
    {
        const BindingFlags Flags = BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance | BindingFlags.Static | BindingFlags.DeclaredOnly;
        int missing = 0;
        foreach (var type in official.GetTypes().Where(type => type.IsVisible))
        {
            if (ours.GetType(type.FullName!) is not { } own) continue;
            missing += Compare(type.FullName!, type.CustomAttributes, own.CustomAttributes);
            foreach (var member in type.GetMembers(Flags))
            {
                if (member is Type || !IsVisible(member)) continue;
                var parameters = member is MethodBase method ? method.GetParameters() : [];
                if (member is MethodBase && !Texts(member.CustomAttributes).Any() && !parameters.Any(p => Texts(p.CustomAttributes).Any())) continue;
                var counterpart = own.GetMember(member.Name, member.MemberType, Flags).FirstOrDefault(m => m is not MethodBase other || Same(parameters, other));
                if (counterpart is null) continue;
                missing += Compare($"{type.FullName}.{member.Name}", member.CustomAttributes, counterpart.CustomAttributes);
                for (int i = 0; i < parameters.Length; i++)
                    missing += Compare($"{type.FullName}.{member.Name}({parameters[i].Name})", parameters[i].CustomAttributes, ((MethodBase)counterpart).GetParameters()[i].CustomAttributes);
            }
        }
        return missing;
    }

    private static bool IsVisible(MemberInfo member) => member switch
    {
        PropertyInfo property => (property.GetMethod ?? property.SetMethod) is { } accessor && (accessor.IsPublic || accessor.IsFamily || accessor.IsFamilyOrAssembly),
        FieldInfo field => field.IsPublic || field.IsFamily,
        MethodBase method => method.IsPublic && (method.IsConstructor || !method.IsSpecialName),
        _ => true,
    };

    private static bool Same(ParameterInfo[] parameters, MethodBase other)
        => other.GetParameters() is var own && own.Length == parameters.Length && !own.Where((p, i) => p.ParameterType.Name != parameters[i].ParameterType.Name).Any();

    private static int Compare(string name, IEnumerable<CustomAttributeData> official, IEnumerable<CustomAttributeData> ours)
    {
        var own = Texts(ours).ToHashSet(StringComparer.Ordinal);
        int missing = 0;
        foreach (var text in Texts(official).Where(text => !own.Contains(text)))
        {
            Console.WriteLine($"{name}: [{text}]");
            missing++;
        }
        return missing;
    }

    private static IEnumerable<string> Texts(IEnumerable<CustomAttributeData> attributes)
        => attributes.Where(a => IsChecked(a.AttributeType.FullName!) && !IsIgnored(a.AttributeType.FullName!))
            .Select(a => $"{a.AttributeType.FullName}({string.Join(", ", a.ConstructorArguments.Select(Text).Concat(a.NamedArguments.Select(n => $"{n.MemberName} = {Text(n.TypedValue)}")))})");

    private static string Text(CustomAttributeTypedArgument argument) => argument.Value switch
    {
        IEnumerable<CustomAttributeTypedArgument> items => string.Join(" ", items.Select(Text)),
        Type type => type.FullName!,
        var value => value?.ToString() ?? "null",
    };
}
