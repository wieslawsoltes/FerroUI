using System;
using System.Collections.Generic;
using System.Linq;
using System.Reflection;
using System.Text;

namespace FerroUI.DotNet.Generator;

/// <summary>What the declaration of a member says by itself: the event a member raises, a list that is made when somebody asks for it, a value that
/// tells of its change, a list made of a text, and a converter, of which FerroUI has the algorithm.</summary>
internal sealed partial class ShimEmitter
{
    private const BindingFlags Declared = BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance | BindingFlags.DeclaredOnly;

    /// <summary>Whether the official code of a member is to be taken as what it says, though its class has its work done by FerroUI (<c>says</c>).</summary>
    private bool IsSaid(Type owner, MethodBase m) => _table.Says.Contains($"{owner.FullName}.{(m.IsConstructor ? "new" : m.Name)}");

    /// <summary>`OnOpened` raises `Opened`, an event of its class that is not routed, and that nobody else keeps the handlers of: with the arguments it takes, or with those made of what it takes.</summary>
    private string? Raising(Type owner, MethodInfo m)
    {
        bool isPosted = _table.Posted.Contains(owner.FullName ?? "");
        if (m.IsStatic || m.IsGenericMethod || !m.IsVirtual && !isPosted || m.ReturnType.FullName != "System.Void" || !m.Name.StartsWith("On", StringComparison.Ordinal)) return null;
        var raised = owner.GetEvent(m.Name[2..], Declared) ?? (m.Name == "OnPropertyChanged" && IsTold(owner) ? owner.GetEvent("PropertyChanged", Declared) : null);
        if (raised?.EventHandlerType?.GetMethod("Invoke")?.GetParameters() is not [_, { ParameterType: var taken }] || owner.GetField(raised.Name + "Event", BindingFlags.Public | BindingFlags.Static) != null || _kernel.ExplicitMembers.Contains($"{GetTypeKey(owner)}::ACCESSORS:{raised.Name}")) return null;
        var given = m.GetParameters();
        string names = string.Join(", ", given.Select(p => Esc(p.Name!)));
        var arguments = given.Length == 0 && taken.FullName == "System.EventArgs" ? "global::System.EventArgs.Empty"
            : given is [{ } one] && taken.IsAssignableFrom(one.ParameterType) ? names
            : given.Length > 0 && taken.GetConstructors().Any(c => c.GetParameters().Select(static p => p.ParameterType).SequenceEqual(given.Select(static p => p.ParameterType))) ? $"new {FormatType(taken)}({names})" : null;
        var raise = $"{Esc(raised.Name)}?.Invoke(this, {arguments})";
        return arguments is null ? null : isPosted ? $"=> global::{_profile.Source.Namespace("Threading.Dispatcher")}.UIThread.Invoke(() => {raise}, global::{_profile.Source.Namespace("Threading.DispatcherPriority")}.Send);" : $"=> {raise};";
    }

    /// <summary>A member that is one call on its first parameter, which it may refuse to be nothing.</summary>
    private string Checked(MethodInfo m, string call)
        => _plain.NeedsArgument(m, m.GetParameters()[0].Name)
            ? $"{{ global::System.ArgumentNullException.ThrowIfNull({Esc(m.GetParameters()[0].Name!)}); {(m.ReturnType.FullName == "System.Void" ? "" : "return ")}{call}; }}" : $"=> {call};";

    /// <summary>Whether the values of a class tell when they change.</summary>
    private static bool IsTold(Type owner)
        => !owner.IsInterface && !IsBaseObject(owner) && GetDirectInterfaces(owner).Any(static i => i.FullName == "System.ComponentModel.INotifyPropertyChanged")
            && Tells(owner, "") != null;

    /// <summary>What tells that a property changed, as a class has it: with the name, or with the arguments of the event.</summary>
    private static string? Tells(Type owner, string property) => owner.GetMethod("OnPropertyChanged", Declared)?.GetParameters() is not [{ ParameterType.FullName: var taken }] ? null
        : taken == "System.String" ? $"OnPropertyChanged(nameof({property}));" : taken == "System.ComponentModel.PropertyChangedEventArgs" ? $"OnPropertyChanged(new(nameof({property})));" : null;

    /// <summary>The field that has the value of a property, by its name and its type.</summary>
    private static FieldInfo? FieldOf(Type owner, PropertyInfo property)
        => owner.GetField($"_{char.ToLowerInvariant(property.Name[0])}{property.Name[1..]}", Declared) is { } field && field.FieldType == property.PropertyType ? field : null;

    /// <summary>The field of a list that is made when somebody asks for it: the only one of its type, for a property that only gives it.</summary>
    private FieldInfo? MadeWhenAsked(Type owner, PropertyInfo property)
        => property.SetMethod is null && property.GetMethod is { IsStatic: false, IsAbstract: false } && !IsPlain(owner, property) && property.GetIndexParameters().Length == 0
            && property.PropertyType is { IsClass: true, IsAbstract: false } list && list.GetInterfaces().Any(static i => i.FullName == "System.Collections.IList") && list.GetConstructor([]) != null
            && owner.GetFields(Declared).Where(f => f.FieldType == list).ToArray() is [{ IsInitOnly: false } field] ? field : null;

    /// <summary>A property with a field the class does more with than to hold it, or null.</summary>
    private bool EmitHeld(StringBuilder sb, Type owner, PropertyInfo p, string header, string indent)
    {
        string type = FormatType(p.PropertyType), key = GetTypeKey(owner);
        if (MadeWhenAsked(owner, p) is { } made)
        {
            if (!_kernel.ExplicitMembers.Contains($"{key}::F:{made.Name}") && !_kernel.ExplicitMembers.Contains($"{key}::P:{made.Name}")) sb.AppendLine($"{indent}private {type} {made.Name};");
            sb.AppendLine($"{indent}{header} => {made.Name} ??= new {type}(){(made.FieldType.Name == "Classes" && IsBaseObject(owner) ? " { Owner = this }" : "")};");
            return true;
        }
        if (!IsTold(owner) || p.GetSetMethod() is null || p.GetGetMethod() is null || IsPlain(owner, p) || FieldOf(owner, p) is not { } field) return false;
        sb.AppendLine($"{indent}private {type} {field.Name};");
        sb.AppendLine($"{indent}{header} {{ get => {field.Name}; set {{ if (global::System.Collections.Generic.EqualityComparer<{type}>.Default.Equals({field.Name}, value)) return; {field.Name} = value; {Tells(owner, Esc(p.Name))} }} }}");
        return true;
    }

    /// <summary>`IsClassesInitialized`: whether somebody asked for the list `Classes`.</summary>
    private string? Initialized(Type owner, PropertyInfo asked)
        => asked.PropertyType.FullName == "System.Boolean" && asked.Name.StartsWith("Is", StringComparison.Ordinal) && asked.Name.EndsWith("Initialized", StringComparison.Ordinal)
            && owner.GetProperty(asked.Name[2..^"Initialized".Length], Declared) is { } list && MadeWhenAsked(owner, list) is { } field ? field.Name + " != null" : null;

    /// <summary>A list whose items are made of the values a text has: the constructor that takes the text, and the text of the values.</summary>
    private static (Type Item, MethodInfo Read, PropertyInfo Value)? ListOfText(Type owner)
    {
        if (owner.BaseType is not { IsGenericType: true } list || list.GetGenericArguments() is not [{ IsClass: true } item] || !list.GetInterfaces().Any(static i => i.FullName == "System.Collections.IList")) return null;
        foreach (var value in item.GetConstructors().Select(static c => c.GetParameters()).Where(static ps => ps.Length == 1).Select(static ps => ps[0].ParameterType))
            if (value.GetMethods(BindingFlags.Public | BindingFlags.Static).FirstOrDefault(m => m.GetParameters() is [{ ParameterType.FullName: "System.String" }] && m.ReturnType.IsGenericType && m.ReturnType.GetGenericArguments() is [var one] && one == value) is { } read
                && item.GetProperties(BindingFlags.Public | BindingFlags.Instance | BindingFlags.DeclaredOnly).Where(p => p.PropertyType == value).ToArray() is [var held])
                return (item, read, held);
        return null;
    }

    private string? FromText(Type owner, ConstructorInfo c)
        => c.GetParameters() is [{ ParameterType.FullName: "System.String" } text] && ListOfText(owner) is { } made
            ? $": this() {{ AddRange(global::System.Linq.Enumerable.Select({FormatType(made.Read.DeclaringType!)}.{made.Read.Name}({Esc(text.Name!)}), static value => new {FormatType(made.Item)}(value))); }}" : null;

    private string? ToText(Type owner, MethodInfo m)
        => m.Name == "ToString" && m.GetParameters().Length == 0 && ListOfText(owner) is { } made ? $"=> string.Join(\",\", global::System.Linq.Enumerable.Select(this, static item => item.{Esc(made.Value.Name)}));" : null;

    /// <summary>Which items of a control need a container: all but those of its own classes (<c>containers</c>).</summary>
    private string? Containing(Type owner, MethodInfo m)
        => m.Name == "NeedsContainerOverride" && _table.Containers.TryGetValue(owner.FullName ?? "", out var own) && m.GetParameters() is [var item, _, var key]
            ? $"{{ {Esc(key.Name!)} = {Esc(item.Name!)} is {string.Join(" or ", own.Split(' '))} ? null : DefaultRecycleKey; return {Esc(key.Name!)} != null; }}" : null;

    /// <summary>`Convert` of a converter FerroUI has (<c>converting</c>), with the settings of the object as numbers. What it does not convert back it refuses,
    /// or says so in a line (<see cref="PlainCode"/>).</summary>
    private string? Converting(Type owner, MethodInfo m)
    {
        if (!_table.Converting.TryGetValue(owner.FullName ?? "", out var number)) return null;
        bool isBack = m.Name == "ConvertBack";
        if (isBack && _plain.Exception(m) is { } refused) return $"=> throw new global::System.{refused}();";
        if (m.Name != "Convert" && (!isBack || _plain.Body(m) != null)) return null;
        var settings = owner.GetProperties(BindingFlags.Public | BindingFlags.Instance | BindingFlags.DeclaredOnly).Where(static p => p.GetGetMethod() != null && p.GetSetMethod() != null).OrderBy(static p => p.Name, StringComparer.Ordinal)
            .Select(p => p.PropertyType.FullName == "System.Boolean" ? $"{Esc(p.Name)} ? 1 : 0" : p.PropertyType.IsEnum ? $"(double){Esc(p.Name)}" : Esc(p.Name));
        var given = m.GetParameters();
        return $"=> global::{_profile.Source.Namespace("Controls.Templates.NativeContent")}.Convert({number}, {(given[0].ParameterType.FullName == "System.Object" ? $"[{Esc(given[0].Name!)}]" : Esc(given[0].Name!))}, {Esc(given[2].Name!)}, [{string.Join(", ", settings)}]{(isBack ? ", true" : "")});";
    }

    /// <summary>The class of the parent of an object that is no element, where it can have one only.</summary>
    private static Type? ParentOf(Type owner)
        => DerivesFrom(owner, ProjectionProfile.Current.Source.Namespace("Visual")) ? null : owner.GetProperty("Parent", BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.DeclaredOnly)?.PropertyType is { } type && DerivesFrom(type, ProjectionProfile.Current.Source.Namespace("Visual")) ? type : null;

    /// <summary>`AffectsMeasure` and its neighbours for the classes of elements: FerroUI hears the changes of the properties itself, and is told once what
    /// they have an effect on (`ferro_dotnet_affects`). A value that may change itself is one more thing it follows. A class that is no element, as a row of
    /// a grid, has a parent of one class.</summary>
    private static string? Effect(Type owner, MethodInfo m)
    {
        var of = m.IsGenericMethodDefinition ? m.GetGenericArguments() is [var given] ? given.Name : null : ParentOf(owner)?.FullName is { } parent ? $"global::{parent}" : null;
        if (!m.IsStatic || of is null || m.GetParameters() is not [{ ParameterType: { IsArray: true } array } properties] || array.GetElementType()!.FullName != ProjectionProfile.Current.Source.PropertyFullName
            || !DerivesFrom(owner, ProjectionProfile.Current.Source.Namespace("Visual")) && ParentOf(owner) is null) return null;
        const string Property = "property";
        var what = m.Name switch
        {
            "AffectsMeasure" => "1", "AffectsArrange" => "2", "AffectsParentMeasure" => "8", "AffectsParentArrange" => "16",
            "AffectsRender" => $"{Property}.PropertyType.IsValueType || {Property}.PropertyType == typeof(string) ? 4u : 36u",
            _ => null,
        };
        const string Interop = "global::FerroUI.DotNet.Interop.";
        return what is null ? null : $"=> {Interop}FerroClasses.Declare(() => {{ foreach (var {Property} in {Esc(properties.Name!)}) {Interop}FerroNative.Check({Interop}FerroImports.Affects((void*){Interop}FerroClasses.Of(typeof({of})), {Property}.Watched, {Property}.Number, {what})); }});";
    }
}
