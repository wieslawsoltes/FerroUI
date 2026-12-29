using System.Globalization;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Runtime.Loader;
using System.Text.Json;
using System.Text.Json.Serialization;

namespace FerroUI.DotNet.Generator;

/// <summary>
/// What only the running assemblies know of their properties: the default values, the classes that give a
/// property another one, the binding modes and what is inherited. <c>--facts</c> runs the static constructors of
/// the assemblies, in a program without windows, and writes it to <c>model/properties.json</c>, from which the properties are generated.
/// </summary>
internal sealed class PropertyFacts
{
    public sealed record Fact(
        [property: JsonPropertyName("default")] string? Default,
        [property: JsonPropertyName("mode")] string? Mode,
        [property: JsonPropertyName("inherits")] bool Inherits,
        // The field of the property, for a class that adds itself to its owners.
        [property: JsonPropertyName("from")] string? From = null,
        [property: JsonPropertyName("validates")] bool Validates = false,
        // The values the property does not take: "NaN, Infinite, Negative, Zero, Undefined", and the greatest one it takes.
        [property: JsonPropertyName("refuses")] string? Refuses = null,
        [property: JsonPropertyName("most")] double? Most = null,
        [property: JsonPropertyName("owner")] string? Owner = null,
        // Whether a direct property can be set, where the setter of its class says another thing.
        [property: JsonPropertyName("writes")] bool? Writes = null);

    public sealed record Override(
        [property: JsonPropertyName("type")] string Type,
        [property: JsonPropertyName("property")] string Property,
        [property: JsonPropertyName("default")] string Default);

    /// <summary>A routed event: the ways it goes, its name where the field has another one, or the field of the class it is taken from.</summary>
    public sealed record EventFact(
        [property: JsonPropertyName("routes")] string? Routes,
        [property: JsonPropertyName("name")] string? Name = null,
        [property: JsonPropertyName("from")] string? From = null);

    [JsonPropertyName("events")] public SortedDictionary<string, EventFact> Events { get; init; } = new(StringComparer.Ordinal);

    [JsonPropertyName("properties")] public SortedDictionary<string, Fact> Properties { get; init; } = new(StringComparer.Ordinal);

    /// <summary>The classes with another default, by the assembly of the property.</summary>
    [JsonPropertyName("overrides")] public SortedDictionary<string, List<Override>> Overrides { get; init; } = new(StringComparer.Ordinal);

    /// <summary>What the static members hold, and the properties of a new object that are no styled/direct properties, where it is not the
    /// default of the type. A name that its class does not declare is that of a property the constructors of the class set.</summary>
    [JsonPropertyName("values")] public SortedDictionary<string, string> Values { get; init; } = new(StringComparer.Ordinal);

    /// <summary>The objects a constructor without parameters gives the styled properties of its object, each after the priority it has there: an object FerroUI has given its own
    /// property is none of .NET. A name that its class does not declare is that of a property of a class above it.</summary>
    [JsonPropertyName("given")] public SortedDictionary<string, string> Given { get; init; } = new(StringComparer.Ordinal);

    /// <summary>The defaults no literal can say, for a person to read.</summary>
    [JsonPropertyName("unknown")] public SortedSet<string> Unknown { get; init; } = new(StringComparer.Ordinal);

    /// <summary>The names of what is not known, without what is said of it.</summary>
    [JsonIgnore] public HashSet<string> Unsaid => field ??= Unknown.Select(static text => text.Split(':')[0]).ToHashSet(StringComparer.Ordinal);

    private static readonly JsonSerializerOptions s_options = new()
    {
        WriteIndented = true,
        DefaultIgnoreCondition = JsonIgnoreCondition.WhenWritingDefault,
        Encoder = System.Text.Encodings.Web.JavaScriptEncoder.UnsafeRelaxedJsonEscaping,
    };

    public static PropertyFacts Load(string path)
        => File.Exists(path) ? JsonSerializer.Deserialize<PropertyFacts>(File.ReadAllText(path), s_options)! : new PropertyFacts();

    /// <summary>What the properties of a new object of each class answer, for the test of it.</summary>
    [JsonIgnore] public SortedDictionary<string, SortedDictionary<string, string>> Fresh { get; private set; } = [];

    public string ToJson() => JsonSerializer.Serialize(this, s_options) + "\n";

    public string FreshToJson() => JsonSerializer.Serialize(Fresh, s_options) + "\n";

    private sealed class Context(string directory) : AssemblyLoadContext("upstream")
    {
        protected override Assembly? Load(AssemblyName name)
        {
            var path = Path.Combine(directory, name.Name + ".dll");
            return File.Exists(path) ? LoadFromAssemblyPath(path) : null;
        }
    }

    public static PropertyFacts Read(string directory, IEnumerable<string> assemblies, PropertyFacts before)
    {
        var context = new Context(directory);
        var facts = new PropertyFacts();
        var loaded = assemblies.Select(name => Path.Combine(directory, name + ".dll")).Where(File.Exists).Select(context.LoadFromAssemblyPath).ToList();
        StartHeadless(context);
        var property = context.LoadFromAssemblyName(new AssemblyName(ProjectionProfile.Current.SourceAssembly("Base"))).GetType(ProjectionProfile.Current.Source.PropertyFullName)!;
        var element = property.Assembly.GetType(ProjectionProfile.Current.Source.BaseObjectFullName)!;
        var registry = property.Assembly.GetType(ProjectionProfile.Current.Source.PropertyRegistryFullName)!;
        var types = loaded.SelectMany(TypesOf).Where(type => !type.ContainsGenericParameters)
            .Where(type => element.IsAssignableFrom(type) || StaticFields(type).Any(field => property.IsAssignableFrom(field.FieldType))).ToList();
        var failed = new HashSet<Type>();
        foreach (var type in types)
            try { RuntimeHelpers.RunClassConstructor(type.TypeHandle); }
            catch (Exception e) when (e is TypeInitializationException or InvalidOperationException)
            {
                failed.Add(type);
                facts.Unknown.Add($"{type.FullName}: {e.InnerException?.Message ?? e.Message}");
            }
        bool Runs(Type? type) => type is null || !failed.Contains(type) && Runs(type.BaseType);

        var fields = types.SelectMany(StaticFields)
            .Where(field => property.IsAssignableFrom(field.FieldType)).Select(field => (Field: field, Value: Value(field))).Where(pair => pair.Value != null).ToList();
        var declared = fields.Where(pair => (Type)Get(pair.Value!, "OwnerType")! == pair.Field.DeclaringType && pair.Field.DeclaringType!.IsVisible).DistinctBy(pair => pair.Value, ReferenceEqualityComparer.Instance)
            .ToDictionary(pair => pair.Value!, pair => pair.Field, ReferenceEqualityComparer.Instance);
        // A class that is no element has properties for others: those are the same, whoever adds itself to the owners.
        foreach (var (field, value) in fields.Where(pair => pair.Field.DeclaringType!.IsVisible && !element.IsAssignableFrom(pair.Field.DeclaringType))) declared.TryAdd(value!, field);
        // A direct property with another owner is an object of its own with the number of the first, which the registry finds by it.
        var properties = property.Assembly.GetType(ProjectionProfile.Current.Source.PropertyRegistryFullName)!;
        var all = properties.GetProperty("Instance", BindingFlags.Public | BindingFlags.Static)!.GetValue(null)!;
        var byNumber = properties.GetMethod("FindRegistered", BindingFlags.NonPublic | BindingFlags.Instance, [typeof(int)])!;
        var number = property.GetProperty("Id", BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance)!;
        // A class that does not see the protected field of the first owner has the property from a class between them that shows it.
        FieldInfo? Home(FieldInfo field, object value) => declared.GetValueOrDefault(value) is not { } home ? null
            : home.IsFamily && !home.DeclaringType!.IsAssignableFrom(field.DeclaringType) && fields.Find(pair => ReferenceEquals(pair.Value, value) && pair.Field.IsPublic && home.DeclaringType.IsAssignableFrom(pair.Field.DeclaringType)).Field is { } shown ? shown : home;
        foreach (var (field, value) in fields)
            facts.Add($"{field.DeclaringType!.FullName}.{field.Name}", field.DeclaringType!, value!,
                Home(field, field.FieldType.Name == "DirectProperty`2" ? byNumber.Invoke(all, [number.GetValue(value)]) ?? value! : value!));

        var routed = property.Assembly.GetType(ProjectionProfile.Current.Source.Namespace("Interactivity.RoutedEvent"))!;
        var events = loaded.SelectMany(TypesOf).Where(type => type.IsVisible && !type.ContainsGenericParameters).SelectMany(StaticFields).Where(field => routed.IsAssignableFrom(field.FieldType))
            .Select(field => (Field: field, Value: Value(field))).Where(pair => pair.Value != null).ToList();
        var home = events.Where(pair => (Type)Get(pair.Value!, "OwnerType")! == pair.Field.DeclaringType).DistinctBy(pair => pair.Value, ReferenceEqualityComparer.Instance)
            .ToDictionary(pair => pair.Value!, pair => pair.Field, ReferenceEqualityComparer.Instance);
        foreach (var (field, value) in events)
        {
            string name = Get(value!, "Name")!.ToString()!;
            bool isOther = home.TryGetValue(value!, out var source) && source != field;
            facts.Events[$"{field.DeclaringType!.FullName}.{field.Name}"] = isOther ? new EventFact(null, From: $"{source!.DeclaringType!.FullName}.{source.Name}")
                : new EventFact(Get(value!, "RoutingStrategies")!.ToString(), name + "Event" == field.Name ? null : name);
        }

        var instance = registry.GetProperty("Instance")!.GetValue(null)!;
        var registered = new[] { "GetRegistered", "GetRegisteredAttached" }.Select(name => registry.GetMethod(name, [typeof(Type)])!).ToArray();
        foreach (var type in types.Where(type => type.IsVisible && element.IsAssignableFrom(type) && type != element && Runs(type)))
            foreach (var value in registered.SelectMany(method => ((System.Collections.IEnumerable)method.Invoke(instance, [type])!).Cast<object>()).Distinct())
                facts.AddOverride(type, value);

        var said = property.Assembly.GetType(ProjectionProfile.Current.Source.Namespace($"Diagnostics.{ProjectionProfile.Current.Source.TypePrefix}ObjectExtensions"))!.GetMethods().First(static m => m.Name == "GetDiagnostic");
        foreach (var type in types.Where(type => type.IsVisible && !type.IsAbstract && element.IsAssignableFrom(type) && type.GetConstructor(Type.EmptyTypes) != null && Runs(type)).OrderBy(Depth))
            facts.AddGiven(type, ((System.Collections.IEnumerable)registered[0].Invoke(instance, [type])!).Cast<object>().Where(static one => !(bool)Get(one, "IsDirect")!), (made, one) => said.Invoke(null, [made, one])!);

        foreach (var type in loaded.SelectMany(TypesOf).Where(type => !type.ContainsGenericParameters && !type.IsEnum && !type.IsInterface && !type.Name.StartsWith('<') && type.Namespace?.StartsWith(ProjectionProfile.Current.Source.CompiledXamlNamespace, StringComparison.Ordinal) != true && !typeof(Delegate).IsAssignableFrom(type) && Runs(type)).OrderBy(Depth).ThenBy(type => type.FullName, StringComparer.Ordinal))
            facts.AddValues(type, field => property.IsAssignableFrom(field) || routed.IsAssignableFrom(field));
        facts.Fresh = global::Fresh.Read(name => context.LoadFromAssemblyName(new AssemblyName(name)));
        facts.Keep(before, loaded.SelectMany(TypesOf).Select(static type => type.FullName!.Replace('+', '.')).ToHashSet(StringComparer.Ordinal));
        return facts;
    }

    /// <summary>Takes over what was known of the types that are not in the assemblies: a package that is for one platform only is not always among them.</summary>
    private void Keep(PropertyFacts before, HashSet<string> types)
    {
        bool IsElsewhere(string member)
        {
            var name = member.Split(':')[0].Replace('+', '.');
            for (int end = name.LastIndexOf('.'); end > 0; end = name.LastIndexOf('.', end - 1))
                if (types.Contains(name[..end])) return false;
            return !types.Contains(name);
        }

        foreach (var (name, fact) in before.Events) if (IsElsewhere(name)) Events.TryAdd(name, fact);
        foreach (var (name, fact) in before.Properties) if (IsElsewhere(name)) Properties.TryAdd(name, fact);
        foreach (var (name, value) in before.Values) if (IsElsewhere(name)) Values.TryAdd(name, value);
        foreach (var (name, value) in before.Given) if (IsElsewhere(name)) Given.TryAdd(name, value);
        foreach (var text in before.Unknown) if (IsElsewhere(text)) Unknown.Add(text);
        foreach (var (assembly, all) in before.Overrides)
        {
            var kept = all.Where(one => IsElsewhere(one.Type)).ToList();
            if (kept.Count == 0) continue;
            if (Overrides.TryGetValue(assembly, out var there)) there.AddRange(kept);
            else Overrides.Add(assembly, kept);
        }
    }

    private static int Depth(Type type) => type.BaseType is { } above ? Depth(above) + 1 : 0;

    /// <summary>A class may ask for the platform before its first object: a splitter does, for its cursors.</summary>
    private static void StartHeadless(Context context)
    {
        var controls = context.LoadFromAssemblyName(new AssemblyName(ProjectionProfile.Current.SourceAssembly("Controls")));
        var headless = context.LoadFromAssemblyName(new AssemblyName(ProjectionProfile.Current.SourceAssembly("Headless")));
        var builder = controls.GetType(ProjectionProfile.Current.Source.Namespace("AppBuilder"))!;
        var made = builder.GetMethods().Single(static m => m is { Name: "Configure", IsGenericMethod: true } && m.GetParameters().Length == 0).MakeGenericMethod(controls.GetType(ProjectionProfile.Current.Source.Namespace("Application"))!).Invoke(null, null);
        made = headless.GetType(ProjectionProfile.Current.Source.Namespace($"Headless.{ProjectionProfile.Current.Source.TypePrefix}HeadlessPlatformExtensions"))!.GetMethod("UseHeadless")!.Invoke(null, [made, Activator.CreateInstance(headless.GetType(ProjectionProfile.Current.Source.Namespace($"Headless.{ProjectionProfile.Current.Source.TypePrefix}HeadlessPlatformOptions"))!)]);
        builder.GetMethod("SetupWithoutStarting")!.Invoke(made, null);
    }

    /// <summary>Leaves out what the classes have in another way in another culture: a program says that when it runs (<c>defaults</c> in <c>bind.json</c>).</summary>
    public PropertyFacts Without(PropertyFacts other)
    {
        foreach (var name in Properties.Keys.Union(other.Properties.Keys).ToArray())
        {
            var fact = Properties.GetValueOrDefault(name) ?? new Fact(null, null, false);
            if (fact.Default == other.Properties.GetValueOrDefault(name)?.Default) continue;
            Unknown.Add($"{name}: of the culture");
            if (fact with { Default = null } is var left && left != new Fact(null, null, false)) Properties[name] = left;
            else Properties.Remove(name);
        }
        foreach (var (mine, others) in new[] { (Values, other.Values), (Given, other.Given) })
            foreach (var name in mine.Keys.Union(others.Keys).Where(name => mine.GetValueOrDefault(name) != others.GetValueOrDefault(name)).ToArray())
            {
                Unknown.Add($"{name}: of the culture");
                mine.Remove(name);
            }
        return this;
    }

    private void AddGiven(Type type, IEnumerable<object> properties, Func<object, object, object> ask)
    {
        object first, second;
        try { (first, second) = (Activator.CreateInstance(type)!, Activator.CreateInstance(type)!); }
        catch (Exception) { return; }
        foreach (var property in properties)
        {
            var name = (string)Get(property, "Name")!;
            var (known, priority) = (ask(first, property), Get(ask(first, property), "Priority")!.ToString()!);
            if (Get(known, "Value") is not { } value || value.GetType().IsValueType && (Type)Get(property, "PropertyType")! != typeof(object) || value is string && (Type)Get(property, "PropertyType")! == typeof(string) || priority is "Inherited" or "Unset" && Get(known, "IsOverriddenCurrentValue") is not true) continue;
            // One that all have is said by the name it has.
            if (Expression(value, (Type)Get(property, "PropertyType")!) is not { } said || !value.GetType().IsValueType && said.StartsWith("new", StringComparison.Ordinal) && ReferenceEquals(value, Get(ask(second, property), "Value"))) { Unknown.Add($"{type.FullName}.{name}: a {value.GetType().Name} of its constructor"); continue; }
            var given = $"{(Get(known, "IsOverriddenCurrentValue") is true ? "Current" : priority)} {said}";
            if (!Above(type.BaseType)) Given[$"{type.FullName}.{name}"] = given;

            bool Above(Type? of) => of != null && (Given.TryGetValue($"{of.FullName}.{name}", out var there) ? there == given : Above(of.BaseType));
        }
    }

    private void AddValues(Type type, Func<Type, bool> isRegistered)
    {
        const BindingFlags Own = BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Static | BindingFlags.DeclaredOnly;
        foreach (var field in StaticFields(type).Where(field => !field.IsLiteral && !isRegistered(field.FieldType))) Record(field.Name, field.FieldType, () => field.GetValue(null));
        foreach (var member in type.GetProperties(Own).Where(p => p.GetIndexParameters().Length == 0 && p.GetGetMethod(true) is { IsPrivate: false })) Record(member.Name, member.PropertyType, () => member.GetSetMethod() != null && !member.PropertyType.IsValueType ? null : member.GetValue(null));
        if (type.IsAbstract || type.IsValueType || !type.IsVisible || type.GetConstructor(Type.EmptyTypes) is null) return;
        object first, second;
        try { (first, second) = (Activator.CreateInstance(type)!, Activator.CreateInstance(type)!); }
        catch (Exception) { return; }
        foreach (var member in type.GetProperties(BindingFlags.Public | BindingFlags.Instance).Where(p => p.GetIndexParameters().Length == 0 && p.GetGetMethod() != null).DistinctBy(p => p.Name))
        {
            var owner = member.DeclaringType!;
            if (owner.Assembly == typeof(object).Assembly || PropertyOf(owner, member.Name) is { } registered && registered.Name != "DirectProperty`2") continue;
            // What changes with the time is no value of the class.
            string? value = Said(member, first);
            if (value != Said(member, second)) continue;
            if (owner == type || owner.IsAbstract && !owner.IsGenericType && !_seen.Contains($"{owner.FullName}.{member.Name}"))
            {
                _seen.Add($"{owner.FullName}.{member.Name}");
                if (value != null) Values[$"{owner.FullName}.{member.Name}"] = value;
            }
            else if (value != null && member.GetSetMethod() != null && value != Above(type.BaseType, member)) Values[$"{type.FullName}.{member.Name}"] = value;
        }

        void Record(string name, Type kind, Func<object?> get)
        {
            // What only another member of the class says is made by hand.
            object? known;
            try { known = get(); } catch (Exception e) { Unknown.Add($"{type.FullName}.{name}: {(e.InnerException ?? e).GetType().Name}"); return; }
            var key = $"{type.FullName}.{name}";
            if (known is null || known.GetType() == type && Number(known, BindingFlags.Public | BindingFlags.NonPublic) is null && IsDefault(type, known)) return;
            string? value = known.GetType() == type ? Number(known, BindingFlags.Public | BindingFlags.NonPublic) : null;
            try { value ??= Expression(known, kind, type) ?? (kind == typeof(object) ? Literal(known, type) : null); } catch (Exception) { }
            if (value is not null && !value.StartsWith(TypeName(type) + ".", StringComparison.Ordinal)) Values[key] = value;
            else if (!IsDefault(known.GetType(), known)) Unknown.Add($"{key}: a {known.GetType().Name}");
        }
    }

    /// <summary>What a type declares for all, for applications or for the packages.</summary>
    private static IEnumerable<FieldInfo> StaticFields(Type type)
        => type.GetFields(BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Static | BindingFlags.DeclaredOnly).Where(static field => !field.IsPrivate && !field.Name.StartsWith('<'));

    /// <summary>A structure that is one number or one text, made from it.</summary>
    private static string? Number(object value, BindingFlags constructors)
        => value.GetType() is { IsValueType: true, IsEnum: false, IsPrimitive: false } type && type.GetFields(BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance) is [{ FieldType: { IsPrimitive: true } or { FullName: "System.String" } } only]
            && type.GetConstructor(constructors | BindingFlags.Instance, [only.FieldType]) != null && Literal(only.GetValue(value)!) is { } number ? $"new {TypeName(type)}({number})" : null;

    private readonly HashSet<string> _seen = new(StringComparer.Ordinal);

    /// <summary>What a property has in a class above this one.</summary>
    private string? Above(Type? type, PropertyInfo member)
    {
        for (; type != null; type = type.BaseType)
            if (Values.TryGetValue($"{type.FullName}.{member.Name}", out var known)) return known;
        return null;
    }

    /// <summary>The class of the framework property behind a property: a direct one has its value from the object.</summary>
    private static Type? PropertyOf(Type owner, string name)
    {
        for (var type = owner; type != null; type = type.BaseType)
            if (type.GetField(name + "Property", BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Static | BindingFlags.DeclaredOnly) is { } field) return field.FieldType;
        return null;
    }

    private static string? Said(PropertyInfo member, object of)
    {
        try { return Expression(member.GetValue(of), member.PropertyType); }
        catch (Exception) { return null; }
    }

    /// <summary>A value as C#: a literal, or a new object of a class whose new objects are like it. Null for the default and what cannot be said. <paramref name="within"/> is
    /// the class that gives the value, which cannot name itself for it.</summary>
    private static string? Expression(object? value, Type kind, Type? within = null)
    {
        if (value is null || value.GetType() is var type && IsDefault(type, value)) return null;
        // What is said of this machine is no value of the class, and the name of this program is that of the one that runs.
        if (value is string text && text.Length != 0)
        {
            if (text == CultureInfo.InstalledUICulture.Name) return null;
            if (text == Assembly.GetEntryAssembly()?.GetName().Name) return "global::System.Reflection.Assembly.GetEntryAssembly()?.GetName().Name";
        }
        if (Literal(value, within) is { } literal && !literal.StartsWith(TypeName(type) + ".", StringComparison.Ordinal)) return literal;
        if (value is Array { Length: 0 }) return "[]";
        if (value is Version version) return $"new {TypeName(type)}({version.ToString().Replace(".", ", ")})";
        if (value is System.Collections.IList { Count: > 0 } items && (type.IsArray || type.IsGenericType && type.GetGenericTypeDefinition() == typeof(List<>))) return Listed(items, type);
        if (type.IsValueType || !type.IsVisible || value is System.Collections.ICollection { Count: > 0 }) return Literal(value, within);
        return Made(value, type, kind) ?? Literal(value, within);
    }

    private static string? Made(object value, Type type, Type kind)
    {
        if (type.GetConstructor(Type.EmptyTypes) is null) return Described(value, type);
        var other = Activator.CreateInstance(type)!;
        foreach (var member in type.GetProperties(BindingFlags.Public | BindingFlags.Instance).Where(p => p.GetIndexParameters().Length == 0 && p.GetGetMethod() != null))
            if (Plain(member, value) != Plain(member, other)) return Described(value, type);
        return type == kind ? "new()" : $"new {TypeName(type)}()";
    }

    /// <summary>A list of values that can all be said, as the versions of OpenGL a platform tries.</summary>
    private static string? Listed(System.Collections.IList items, Type type)
    {
        var said = items.Cast<object?>().Select(static item => item is null ? null : Literal(item) ?? Described(item, item.GetType())).ToArray();
        return said.Contains(null) ? null : $"new {TypeName(type.IsArray ? type.GetElementType()! : type)}{(type.IsArray ? "[]" : "")} {{ {string.Join(", ", said)} }}";
    }

    /// <summary>An object by what its constructor takes and by what can be set of it.</summary>
    private static string? Described(object value, Type type)
    {
        string? Said(PropertyInfo member) => member.GetValue(value) is { } held ? held is IReadOnlyList<string> texts ? $"[{string.Join(", ", texts.Select(text => JsonSerializer.Serialize(text, s_options)))}]" : Literal(held) : "null";
        var members = type.GetProperties(BindingFlags.Public | BindingFlags.Instance).Where(p => p.GetIndexParameters().Length == 0 && p.GetGetMethod() != null).ToArray();
        foreach (var constructor in type.GetConstructors().OrderBy(c => c.GetParameters().Length))
        {
            var taken = constructor.GetParameters().Select(parameter => members.FirstOrDefault(m => string.Equals(m.Name, parameter.Name, StringComparison.OrdinalIgnoreCase) && m.PropertyType == parameter.ParameterType)).ToArray();
            if (taken.Any(member => member is null || Said(member) is null)) continue;
            var others = members.Where(m => !taken.Contains(m) && m.GetValue(value) is { } held && !IsDefault(held.GetType(), held)).ToArray();
            if (others.Any(m => m.GetSetMethod() is null || Said(m) is null)) continue;
            var set = others.Length == 0 ? "" : $" {{ {string.Join(", ", others.Select(m => $"{m.Name} = {Said(m)}"))} }}";
            return $"new {TypeName(type)}({string.Join(", ", taken.Select(m => Said(m!)))}){set}";
        }
        // One of the objects a class shares is what its private constructor makes of one member of an enumeration, or of one text.
        if (type.GetConstructors(BindingFlags.NonPublic | BindingFlags.Instance).FirstOrDefault(IsMaker) is not { } maker || MadeOf(maker)!.GetValue(value) is not { } kind || Literal(kind) is not { } made) return null;
        var other = maker.Invoke([kind]);
        return members.All(m => Plain(m, value) == Plain(m, other)) ? $"new {TypeName(type)}({made})" : null;
    }

    /// <summary>Whether a constructor that is not public makes the objects a class shares, each of one member of an enumeration or of one text.</summary>
    public static bool IsMaker(ConstructorInfo c)
        => (c.IsPrivate || c.IsAssembly) && MadeOf(c) != null && c.DeclaringType!.GetProperties(BindingFlags.Public | BindingFlags.Static).Any(p => p.PropertyType == c.DeclaringType && p.GetSetMethod() is null);

    /// <summary>The property that says which member or which text a constructor was given.</summary>
    private static PropertyInfo? MadeOf(ConstructorInfo c)
        => c is { DeclaringType: { IsClass: true, ContainsGenericParameters: false } type } && c.GetParameters() is [{ ParameterType: var kind }] && (kind.IsEnum || kind.FullName == "System.String")
            && type.GetProperties(BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance).Where(p => p.PropertyType == kind && p.GetGetMethod(!kind.IsEnum) != null).ToArray() is [var only] ? only : null;

    private static string? Plain(PropertyInfo member, object of)
    {
        try { return member.GetValue(of) is { } value ? value.GetType().IsValueType || value is string ? value.ToString() : value.GetType().FullName : null; }
        catch (Exception) { return null; }
    }

    private static IEnumerable<Type> TypesOf(Assembly assembly)
    {
        try { return assembly.GetTypes(); }
        catch (ReflectionTypeLoadException e) { return e.Types.OfType<Type>(); }
    }

    private static object? Value(FieldInfo field)
    {
        try { return field.GetValue(null); }
        catch (Exception) { return null; }
    }

    private static object? Get(object target, string name) => target.GetType().GetProperty(name, BindingFlags.Public | BindingFlags.Instance | BindingFlags.FlattenHierarchy) is { } p ? p.GetValue(target) : null;

    private static object Metadata(object property, Type type)
        => property.GetType().GetMethods().First(m => m.Name == "GetMetadata" && !m.IsGenericMethod && m.GetParameters() is [{ ParameterType: var p }] && p == typeof(Type)).Invoke(property, [type])!;

    private static (Type Type, object? Value) DefaultOf(object property, Type type)
    {
        var metadata = Metadata(property, type);
        var direct = (bool)Get(property, "IsDirect")!;
        return ((Type)Get(property, "PropertyType")!, metadata.GetType().GetProperty(direct ? "UnsetValue" : "DefaultValue")?.GetValue(metadata));
    }

    private void Add(string name, Type owner, object property, FieldInfo? declared)
    {
        var (type, value) = DefaultOf(property, owner);
        var mode = Get(Metadata(property, owner), "DefaultBindingMode")!.ToString();
        string? literal = null;
        if (declared != null && declared.DeclaringType != owner)
        {
            var source = declared.DeclaringType!;
            var sourceMode = Get(Metadata(property, source), "DefaultBindingMode")!.ToString();
            if (!Equals(value, DefaultOf(property, source).Value)) literal = value is null || IsDefault(type, value) ? $"default({TypeName(type)})" : Literal(value);
            Properties[name] = new Fact(literal, mode == sourceMode || mode == "Default" ? null : mode, false, $"{source.FullName}.{declared.Name}", Validates(property, owner) && !Validates(property, source));
            return;
        }
        if (value != null && !IsDefault(type, value) && (literal = Literal(value) ?? Expression(value, typeof(object))) == null) Unknown.Add($"{name}: {value.GetType().FullName}");
        var fact = new Fact(literal, mode is "Default" or "OneWay" ? null : mode, (bool)Get(property, "Inherits")!, null, Validates(property, owner));
        fact = WithLimits(fact, name, property, type);
        if ((bool)Get(property, "IsDirect")!)
        {
            var accessor = owner.GetProperty((string)Get(property, "Name")!, BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance | BindingFlags.DeclaredOnly);
            bool writes = !(bool)Get(property, "IsReadOnly")!;
            if (accessor != null && accessor.SetMethod is { IsPrivate: false, IsAssembly: false } != writes) fact = fact with { Writes = writes };
        }
        if ((Type)Get(property, "OwnerType")! is var registered && registered != owner && registered.IsVisible) fact = fact with { Owner = TypeName(registered) };
        if (fact != new Fact(null, null, false)) Properties[name] = fact;
    }

    /// <summary>Tries the values a property is known to refuse: numbers, thicknesses, times and names of an enum.</summary>
    private Fact WithLimits(Fact fact, string name, object property, Type type)
    {
        if (property.GetType().GetProperty("ValidateValue")?.GetValue(property) is not Delegate validate) return fact;
        bool Takes(object value) => (bool)validate.DynamicInvoke(value)!;
        Func<double, object>? make =
            type == typeof(double) ? static v => v
            : type == typeof(int) ? static v => (int)v
            : type == typeof(TimeSpan) ? static v => TimeSpan.FromSeconds(v)
            : type.FullName == ProjectionProfile.Current.Source.Namespace("Thickness") ? v => Activator.CreateInstance(type, v)!
            : null;
        if (type.IsEnum && !Takes(Enum.ToObject(type, 12345))) return fact with { Refuses = "Undefined" };
        if (make is null)
        {
            Unknown.Add($"{name}: what it refuses, {type.Name}");
            return fact;
        }
        var refused = new List<string>();
        bool isReal = type == typeof(double) || type.FullName == ProjectionProfile.Current.Source.Namespace("Thickness");
        if (isReal && !Takes(make(double.NaN))) refused.Add("NaN");
        if (isReal && !Takes(make(double.PositiveInfinity))) refused.Add("Infinite");
        if (!Takes(make(-1))) refused.Add("Negative");
        if (!Takes(make(0))) refused.Add("Zero");
        double? most = null;
        if (!Takes(make(1000000)))
        {
            var (low, high) = (1.0, 1000000.0);
            while (high - low > 1e-9 && Math.BitDecrement(high) > low) _ = Takes(make((low + high) / 2)) ? low = (low + high) / 2 : high = (low + high) / 2;
            most = Math.Round(low, 6);
        }
        return refused.Count == 0 && most is null ? fact : fact with { Refuses = string.Join(", ", refused), Most = most };
    }

    private static bool Validates(object property, Type type) => Get(Metadata(property, type), "EnableDataValidation") is true;

    private void AddOverride(Type type, object property)
    {
        var (valueType, value) = DefaultOf(property, type);
        if (Equals(value, DefaultOf(property, type.BaseType!).Value)) return;
        var owner = (Type)Get(property, "OwnerType")!;
        // The class that declares the property has its default from the declaration.
        if (owner == type) return;
        var name = $"{owner.FullName}.{Get(property, "Name")}";
        var literal = value is null || IsDefault(valueType, value) ? $"default({TypeName(valueType)})" : Literal(value);
        if (literal is null) { Unknown.Add($"{type.FullName}: {name}: {value!.GetType().FullName}"); return; }
        var assembly = owner.Assembly.GetName().Name!;
        if (!Overrides.TryGetValue(assembly, out var list)) Overrides[assembly] = list = [];
        if (!list.Exists(known => known.Type == type.FullName && known.Property == name)) list.Add(new Override(type.FullName!, name, literal));
    }

    private static bool IsDefault(Type type, object value) => type.IsValueType && Nullable.GetUnderlyingType(type) is null && value.Equals(Activator.CreateInstance(type));

    private static string TypeName(Type type)
    {
        if (Nullable.GetUnderlyingType(type) is { } inner) return TypeName(inner) + "?";
        if (type.IsGenericType) return $"global::{type.FullName![..type.FullName!.IndexOf('`')]}<{string.Join(", ", type.GetGenericArguments().Select(TypeName))}>";
        return "global::" + type.FullName!.Replace('+', '.');
    }

    private static string Number(double value)
        => double.IsNaN(value) ? "double.NaN" : double.IsPositiveInfinity(value) ? "double.PositiveInfinity" : double.IsNegativeInfinity(value) ? "double.NegativeInfinity"
            : value == double.MaxValue ? "double.MaxValue" : value == double.MinValue ? "double.MinValue" : value.ToString("R", CultureInfo.InvariantCulture) + "d";

    /// <summary>A template that makes a control, as one of items makes their panel: by the class of what it makes, and what is set of that.</summary>
    private static string? Built(object template, Type type)
    {
        if (type.GetMethod("Build", Type.EmptyTypes)!.Invoke(template, null) is not { } control) return null;
        var (of, set) = (control.GetType(), new List<string>());
        var isSet = of.GetMethods().First(static m => m.Name == "IsSet" && !m.IsGenericMethod);
        foreach (var member in of.GetProperties(BindingFlags.Public | BindingFlags.Instance).Where(static p => p.GetSetMethod() != null))
        {
            var field = of.GetField(member.Name + "Property", BindingFlags.Public | BindingFlags.Static | BindingFlags.FlattenHierarchy);
            if (field?.GetValue(null) is not { } property || Get(property, "IsDirect") is true || isSet.Invoke(control, [property]) is not true) continue;
            if (member.GetValue(control) is not { } held || Literal(held) is not { } said) return null;
            set.Add($"{member.Name} = {said}");
        }
        return $"new {TypeName(type)[..^1]}?>(static () => new {TypeName(of)}{(set.Count == 0 ? "()" : $" {{ {string.Join(", ", set)} }}")})";
    }

    /// <summary>A value as C#, null for one that cannot be said.</summary>
    private static string? Literal(object value, Type? within = null)
    {
        static IEnumerable<Type> Above(Type? of) { for (; of != null && of != typeof(object); of = of.BaseType) yield return of; }
        var type = value.GetType();
        double Of(string name) => Convert.ToDouble(Get(value, name), CultureInfo.InvariantCulture);
        string New(params string[] members) => $"new {TypeName(type)}({string.Join(", ", members.Select(member => Number(Of(member))))})";
        if (type.IsEnum) return Enum.IsDefined(type, value) ? $"{TypeName(type)}.{Enum.GetName(type, value)}" : $"({TypeName(type)}){Convert.ToInt64(value)}";
        switch (value)
        {
            case bool flag: return flag ? "true" : "false";
            case double number: return Number(number);
            case float number: return number.ToString("R", CultureInfo.InvariantCulture) + "f";
            case int number: return number == int.MaxValue ? "int.MaxValue" : number == int.MinValue ? "int.MinValue" : number.ToString(CultureInfo.InvariantCulture);
            case long number: return number.ToString(CultureInfo.InvariantCulture) + "L";
            case uint number: return number.ToString(CultureInfo.InvariantCulture) + "u";
            case ulong number: return number.ToString(CultureInfo.InvariantCulture) + "ul";
            case byte or sbyte or short or ushort: return Convert.ToInt32(value, CultureInfo.InvariantCulture).ToString(CultureInfo.InvariantCulture);
            case decimal number: return number == decimal.MaxValue ? "decimal.MaxValue" : number == decimal.MinValue ? "decimal.MinValue" : number.ToString(CultureInfo.InvariantCulture) + "m";
            case string text: return JsonSerializer.Serialize(text, s_options);
            case char letter: return $"'{(letter == '\'' || letter == '\\' ? "\\" : "")}{letter}'";
            case TimeSpan time: return $"global::System.TimeSpan.FromTicks({time.Ticks}L)";
        }
        var srcRoot = ProjectionProfile.Current.Source.RootNamespace;
        var relName = type.FullName?.StartsWith(srcRoot + ".", StringComparison.Ordinal) == true ? type.FullName[(srcRoot.Length + 1)..] : type.FullName;
        switch (relName)
        {
            case "Thickness": return New("Left", "Top", "Right", "Bottom");
            case "CornerRadius": return New("TopLeft", "TopRight", "BottomRight", "BottomLeft");
            case "Point": case "Vector": return New("X", "Y");
            case "Size": return New("Width", "Height");
            case "Rect": return New("X", "Y", "Width", "Height");
            case "RelativePoint":
                var point = Get(value, "Point")!;
                return $"new {TypeName(type)}({Number(Convert.ToDouble(Get(point, "X")))}, {Number(Convert.ToDouble(Get(point, "Y")))}, global::{srcRoot}.RelativeUnit.{Get(value, "Unit")})";
            case "RelativeRect":
                var rect = Get(value, "Rect")!;
                return $"new {TypeName(type)}({string.Join(", ", new[] { "X", "Y", "Width", "Height" }.Select(side => Number(Convert.ToDouble(Get(rect, side)))))}, global::{srcRoot}.RelativeUnit.{Get(value, "Unit")})";
            case "Controls.GridLength": return $"new {TypeName(type)}({Number(Of("Value"))}, global::{srcRoot}.Controls.GridUnitType.{Get(value, "GridUnitType")})";
            case "Media.HsvColor": return New("A", "H", "S", "V");
            case "Media.HslColor": return New("A", "H", "S", "L");
            case "Media.Color": return $"{TypeName(type)}.FromArgb({string.Join(", ", new[] { "A", "R", "G", "B" }.Select(part => $"0x{Get(value, part):X2}"))})";
            case "Animation.IterationCount": return $"new {TypeName(type)}({Get(value, "Value")}ul, global::{srcRoot}.Animation.IterationType.{Get(value, "RepeatType")})";
            case "Media.FontFamily": return Get(value, "Name")?.ToString() == "$Default" ? $"global::{srcRoot}.Media.FontFamily.Default" : null;
            case "Media.Immutable.ImmutableSolidColorBrush":
                var color = Get(value, "Color")!;
                return $"new {TypeName(type)}(0x{color.GetType().GetMethod("ToUInt32")!.Invoke(color, null):X8}u)";
        }
        if (type.IsGenericType && type.GetGenericTypeDefinition().FullName == ProjectionProfile.Current.Source.Namespace("Controls.Templates.FuncTemplate`1")) return Built(value, type);
        if (type.IsVisible && Number(value, BindingFlags.Public) is { } made) return made;
        // A value a static member of its class or of its base class names, as TextTrimming.None, or one of a class with nothing else beside it, as TextDecorations.Underline.
        var named = type is { IsVisible: true, IsValueType: false } && type.Assembly != typeof(object).Assembly ? type.Assembly.GetExportedTypes().Where(t => t is { IsAbstract: true, IsSealed: true } && t != within && t.Namespace == type.Namespace) : [];
        foreach (var t in Above(type).Concat(named))
            foreach (var member in t.GetProperties(BindingFlags.Public | BindingFlags.Static).Where(p => p.GetIndexParameters().Length == 0 && t.IsVisible))
                try { if (ReferenceEquals(member.GetValue(null), value) || type.IsValueType && value.Equals(member.GetValue(null))) return $"{TypeName(t)}.{member.Name}"; } catch (Exception) { }
        return null;
    }
}
