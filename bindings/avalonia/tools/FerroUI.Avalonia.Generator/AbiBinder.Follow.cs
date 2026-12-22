using System;
using System.Collections.Generic;
using System.Linq;
using System.Reflection;
using System.Text;

namespace FerroUI.Avalonia.Generator;

/// <summary>Values both sides have in another form, and the collections of .NET that have the items of one of FerroUI.</summary>
internal sealed partial class AbiBinder
{
    // ---- Values in another form ------------------------------------------------------------------------------------------------

    /// <summary>The structs of C that are a value of the base library of .NET in another form, as a date.</summary>
    private static readonly Dictionary<string, Type> _turned = new(StringComparer.Ordinal);

    /// <summary>Whether a struct of C is such a value: it has the name of the type, and one constructor of that takes the fields.</summary>
    private bool IsTurned(string c, Type t)
    {
        if (t.Namespace != "System" || !t.IsValueType || c != "FerroBase" + t.Name || !model.Structs.TryGetValue(c, out var fields) || MadeOf(t, fields) is null) return false;
        _turned[c] = t;
        return true;
    }

    private static ConstructorInfo? MadeOf(Type t, (string Type, string Name)[] fields)
        => t.GetConstructors().FirstOrDefault(one => one.GetParameters().Select(static p => AbiModel.Snake(p.Name!)).SequenceEqual(fields.Select(static f => f.Name)));

    /// <summary>The structs the functions an assembly calls take and give for such values, which turn one into the other.</summary>
    private void EmitTurned(StringBuilder sb, IEnumerable<string> used)
    {
        foreach (var c in used.SelectMany(name => model.Functions[name]).Select(static p => p.Type.Replace("const ", "").TrimEnd('*')).Distinct().Where(_turned.ContainsKey).Order(StringComparer.Ordinal))
        {
            var (t, fields) = (_turned[c], model.Structs[c]);
            string type = format(t), taken = string.Join(", ", MadeOf(t, fields)!.GetParameters().Zip(fields, (p, f) => p.ParameterType.IsEnum ? $"({format(p.ParameterType)}){f.Name}" : f.Name));
            sb.AppendLine($"        /// <summary>A <c>{t.FullName}</c> as FerroUI has it.</summary>").AppendLine($"        internal readonly struct {c}({type} value)").AppendLine("        {");
            foreach (var f in fields) sb.AppendLine($"            private readonly {Plain[f.Type]} {f.Name} = ({Plain[f.Type]})value.{t.GetProperties().First(p => AbiModel.Snake(p.Name) == f.Name).Name};");
            sb.AppendLine($"            internal {type} Value => new({taken});");
            sb.AppendLine($"            internal static {type}[] List(nint first, nint count) {{ var all = new {type}[count]; for (int i = 0; i < all.Length; i++) all[i] = (({c}*)first)[i].Value; return all; }}");
            sb.AppendLine("        }");
        }
    }

    // ---- Collections that follow one of FerroUI --------------------------------------------------------------------------------

    /// <summary>The members of a collection of .NET that change it, and those of FerroUI.</summary>
    private static readonly Dictionary<string, string> Changing = new(StringComparer.Ordinal) { ["InsertItem"] = "insert", ["SetItem"] = "set", ["RemoveItem"] = "remove_at", ["ClearItems"] = "clear" };

    /// <summary>What a collection is of whose items FerroUI has, checks and changes itself, as the dates of a calendar: an <c>ObservableCollection</c> that owns
    /// the one of FerroUI. .NET changes that one, and does what it says changed.</summary>
    private Type? Following(Type owner)
        => IsOwned(owner) && owner.BaseType is { IsConstructedGenericType: true } above && above.GetGenericTypeDefinition().FullName == "System.Collections.ObjectModel.ObservableCollection`1" ? above.GenericTypeArguments[0] : null;

    private IEnumerable<string> FollowingMembers(Type owner, string name, Type of)
    {
        const string Interop = "global::FerroUI.Avalonia.Interop.";
        string item = format(of);
        string Read(string what, (string, Type, bool)[] taken, Type gives) => Bind(owner, [what], false, taken, gives, []) ?? throw new InvalidOperationException($"{owner.FullName} has no {what}: {Why}");
        var hears = Event(owner, owner.GetEvent("CollectionChanged")!) ?? throw new InvalidOperationException($"nothing says that {owner.FullName} changes");
        yield return $"internal readonly {Interop}FerroOwned _ferro;";
        yield return $"private {Interop}FerroEvent? _followed;";
        // FerroUI gives another object for what it was given: the one of the application is the item.
        if (!of.IsValueType) yield return $"private {item}? _given;";
        yield return $"internal {name}(ulong ferro) {{ _ferro = new(ferro); Follow(); }}";
        yield return $"ulong {Interop}IFerroOwned.FerroHandle => FerroHandle;";
        yield return "internal ulong FerroHandle => _ferro.Handle;";
        yield return $"private {item} ItemAt(int index) {Read("get", [("index", typeof(int), false)], of)}";
        yield return $"private int Known() {Read("count", [], typeof(int))}";
        yield return $"private void Follow() {{ {Interop}FerroEvent.OfPlaces(ref _followed, this, FerroHandle, &FerroAbi.{hears}).Placed += Take; Take(-1, 0, 0); }}";
        yield return "private void Take(int at, int removed, int added) { if (at < 0) { if (Count > 0) base.ClearItems(); (at, added) = (0, Known()); } "
            + $"if (removed == 1 && added == 1) {{ base.SetItem(at, {Coming(of)}); return; }} for (; removed > 0; removed--) base.RemoveItem(at); for (; added > 0; added--, at++) base.InsertItem(at, {Coming(of)}); }}";
    }

    /// <summary>A list of .NET an object has for good, with the items of one of FerroUI: it is made when somebody asks for it, does what FerroUI tells of its
    /// own (`x_changed`), and gives FerroUI its items when .NET has changed it (`set_x`). Where one side answers a change with another, that is the next.</summary>
    public IReadOnlyList<string>? Mirrored(Type owner, PropertyInfo p, out string getter)
    {
        const string Interop = "global::FerroUI.Avalonia.Interop.", Linq = "global::System.Linq.Enumerable.";
        getter = "";
        if (!IsOwned(owner) || p.SetMethod != null || !p.PropertyType.IsConstructedGenericType || p.PropertyType.GetGenericTypeDefinition().FullName != "Avalonia.Collections.AvaloniaList`1") return null;
        string name = p.Name, snake = AbiModel.Snake(name), held = $"_{char.ToLowerInvariant(name[0])}{name[1..]}", list = format(p.PropertyType);
        var all = p.PropertyType.GenericTypeArguments[0].MakeArrayType();
        if (Bind(owner, [snake], false, [], all, []) is not { } read || Bind(owner, ["set_" + snake], false, [("value", all, false)], null, []) is not { } write) return null;
        if (model.Members[FormOf(owner).Type!.Path].FirstOrDefault(i => i.Name == snake + "_changed" && i.Function != null)?.Function is not { } hears || !IsSubscription(hears, "callback")) return null;
        Used.Add(hears);
        getter = $"{held} ?? Followed{name}()";
        return
        [
            $"private {list} {held};",
            $"private {Interop}FerroEvent {held}Changed;",
            $"private bool {held}Moves;",
            $"private {format(all)} Read{name}() {read}",
            $"private void Write{name}({format(all)} value) {write}",
            $"private {list} Followed{name}() {{ {held} = new(Read{name}()); {Interop}FerroEvent.OfPlaces(ref {held}Changed, this, FerroHandle, &FerroAbi.{hears}).Placed += Take{name}; {held}.CollectionChanged += (_, _) => Give{name}(); return {held}; }}",
            $"private void Take{name}(int at, int removed, int added) {{ if ({held}Moves) return; {held}Moves = true; try {{ var all = Read{name}(); if (at < 0) {{ {held}.Clear(); (at, added) = (0, all.Length); }} "
                + $"if (removed > 0) {held}.RemoveRange(at, removed); if (added > 0) {held}.InsertRange(at, all[at..(at + added)]); }} finally {{ {held}Moves = false; }} if (!{Linq}SequenceEqual({held}, Read{name}())) Give{name}(); }}",
            $"private void Give{name}() {{ if ({held}Moves) return; {held}Moves = true; try {{ Write{name}({Linq}ToArray({held})); }} finally {{ {held}Moves = false; }} if (!{Linq}SequenceEqual({held}, Read{name}())) Take{name}(-1, 0, 0); }}",
        ];
    }

    private static string Coming(Type of) => of.IsValueType ? "ItemAt(at)" : "_given ?? ItemAt(at)";

    /// <summary>A member of such a collection. Those that hear of a change run below the call.</summary>
    private string? Followed(Type owner, MethodInfo m, Type of)
    {
        var ps = m.GetParameters().Select(static p => (p.Name!, ParameterType: Passed(p), p.IsOut)).ToArray();
        var returns = m.ReturnType.FullName == "System.Void" ? null : m.ReturnType;
        if (Bind(owner, [Changing.GetValueOrDefault(m.Name) ?? table.Members.GetValueOrDefault(KeyOf(owner, m.Name, m.GetParameters())) ?? AbiModel.Snake(m.Name)], false, ps, returns, []) is not { } body) return null;
        if (returns != null) return body;
        body = ElementBinder.Entered(body);
        return ps.FirstOrDefault(p => !of.IsValueType && p.ParameterType == of).Item1 is { } given ? $"{{ _given = {Escape(given)}; try {body} finally {{ _given = null; }} }}" : body;
    }
}
