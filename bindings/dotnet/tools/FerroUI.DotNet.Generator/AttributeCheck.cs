using System.Reflection;

namespace FerroUI.DotNet.Generator;

/// <summary>
/// Compares the attributes markup and the compilers read on every public member with those of the assemblies the
/// package replaces. The generator copies them; on a member written by hand they are written by hand too, and
/// one that is missing shows only in an application (a property is no longer the content of its element).
/// </summary>
internal static class AttributeCheck
{
    /// <summary>What is written of a member: what markup, a compiler, an editor or the analyzers of an application read.</summary>
    internal static bool IsWritten(string name)
        => name.StartsWith(ProjectionProfile.Current.Source.Namespace("Metadata."), StringComparison.Ordinal) || name.StartsWith(ProjectionProfile.Current.Source.Namespace("Controls.Metadata."), StringComparison.Ordinal)
            || name.StartsWith("System.Diagnostics.CodeAnalysis.", StringComparison.Ordinal) && !name.EndsWith("SuppressMessageAttribute", StringComparison.Ordinal)
            || name.StartsWith("System.ComponentModel.", StringComparison.Ordinal) && name.EndsWith("BrowsableAttribute", StringComparison.Ordinal)
            || name.StartsWith("System.Runtime.CompilerServices.", StringComparison.Ordinal) && (name.Contains(".Caller") || name.Contains(".InterpolatedStringHandler"))
            || name == ProjectionProfile.Current.Source.Namespace("Data.AssignBindingAttribute")
            || name == ProjectionProfile.Current.Source.Namespace("Controls.ResolveByNameAttribute")
            || name == ProjectionProfile.Current.Source.Namespace($"Remote.Protocol.{ProjectionProfile.Current.Source.TypePrefix}RemoteMessageGuidAttribute")
            || name is "System.ComponentModel.TypeConverterAttribute"
                or "System.Reflection.DefaultMemberAttribute" or "System.ObsoleteAttribute" or "System.ThreadStaticAttribute" or "System.Diagnostics.DebuggerDisplayAttribute"
                or "System.Runtime.Versioning.SupportedOSPlatformAttribute" or "System.Runtime.Versioning.UnsupportedOSPlatformAttribute" or "System.Runtime.CompilerServices.InlineArrayAttribute"
                or "System.Runtime.CompilerServices.CollectionBuilderAttribute" or "System.Runtime.CompilerServices.OverloadResolutionPriorityAttribute";

    /// <summary>What is compared: not what names a field or a member the original has inside.</summary>
    private static bool IsChecked(string name) => IsWritten(name) && !name.Contains(".MemberNotNull", StringComparison.Ordinal) && !name.EndsWith("DebuggerDisplayAttribute", StringComparison.Ordinal);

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
        => attributes.Where(a => IsChecked(a.AttributeType.FullName!))
            .Select(a => $"{a.AttributeType.FullName}({string.Join(", ", a.ConstructorArguments.Select(Text).Concat(a.NamedArguments.Select(n => $"{n.MemberName} = {Text(n.TypedValue)}")))})");

    private static string Text(CustomAttributeTypedArgument argument) => argument.Value switch
    {
        IEnumerable<CustomAttributeTypedArgument> items => string.Join(" ", items.Select(Text)),
        Type type => type.FullName!,
        var value => value?.ToString() ?? "null",
    };
}
