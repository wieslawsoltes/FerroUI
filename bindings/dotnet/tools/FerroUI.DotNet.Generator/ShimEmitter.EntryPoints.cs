using System.Reflection;
using System.Text;

namespace FerroUI.DotNet.Generator;

/// <summary>
/// Classes that are tables of functions of a native library, as those of OpenGL and EGL. The metadata says for each method the names of the
/// function, the version or the extension that has it, and whether it may be missing. The table has the addresses, and a method is one call of
/// its address, so it runs on every thread that the library allows and has no call of FerroUI in between.
/// </summary>
internal sealed partial class ShimEmitter
{
    private static string EntryPointAttribute => ProjectionProfile.Current.Source.Namespace("SourceGenerator.GetProcAddressAttribute");
    private const BindingFlags EntryMembers = BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance | BindingFlags.DeclaredOnly;

    /// <summary>A function of the table: the method, the names it is looked for by with the condition of each, and whether it may be missing.</summary>
    private sealed record EntryPoint(MethodInfo Method, (string Name, string? Condition)[] Names, bool IsOptional)
    {
        public string Address => "_addr_" + Method.Name;
    }

    private readonly Dictionary<Type, EntryPoint[]> _entryPoints = [];

    private EntryPoint[] EntryPoints(Type t)
    {
        if (_entryPoints.TryGetValue(t, out var known)) return known;
        var found = t.IsClass ? t.GetMethods(EntryMembers).Where(static m => HasAttr(m, EntryPointAttribute)).OrderBy(static m => m.MetadataToken).ToArray() : [];
        return _entryPoints[t] = [.. found.Select(m => Entry(m, Loader(t)!))];
    }

    /// <summary>The private method that fills the table: it takes what finds an address, and after it what is known of the context.</summary>
    private static MethodInfo? Loader(Type t)
        => t.GetMethods(EntryMembers).FirstOrDefault(static m => m.IsPrivate && m.Name == "Initialize" && m.GetParameters() is [{ ParameterType.Name: "Func`2" }, ..]);

    private EntryPoint Entry(MethodInfo m, MethodInfo loader)
    {
        var names = new List<(string, string?)>();
        bool isOptional = false;
        var context = loader.GetParameters() is [_, var second] ? Esc(second.Name!) : "";
        foreach (var said in m.GetCustomAttributesData())
        {
            var given = said.ConstructorArguments.Select(static a => a.Value).ToArray();
            var profile = given.Length > 0 && said.ConstructorArguments[^1].ArgumentType is { IsEnum: true } kind ? $" && {context}.Version.Type == ({FormatType(kind)}){given[^1]}" : "";
            switch (said.AttributeType.Name)
            {
                case "GetProcAddressAttribute":
                    isOptional = given.OfType<bool>().FirstOrDefault();
                    if (given.OfType<string>().FirstOrDefault() is { } name) names.Add((name, null));
                    break;
                case "GlMinVersionEntryPoint":
                    names.Add(((string)given[0]!, $"({context}.Version.Major > {given[1]} || {context}.Version.Major == {given[1]} && {context}.Version.Minor >= {given[2]}){profile}"));
                    break;
                case "GlExtensionEntryPoint":
                    names.Add(((string)given[0]!, $"{context}.Extensions.Contains(\"{given[1]}\"){profile}"));
                    break;
            }
        }
        return new(m, [.. names], isOptional);
    }

    private static bool IsBoolean(Type t) => t.FullName == "System.Boolean";

    /// <summary>What a parameter or a result is on the side of the library: an array and a reference are addresses, a truth is a number.</summary>
    private string Native(Type t) => t.IsByRef || t.IsArray ? (t.IsByRef ? Native(t.GetElementType()!) : FormatType(t.GetElementType()!)) + "*" : IsBoolean(t) ? "int" : FormatType(t);

    private string Signature(EntryPoint one) => $"delegate* unmanaged[Stdcall]<{string.Concat(one.Method.GetParameters().Select(p => Native(p.ParameterType) + ", "))}{Native(one.Method.ReturnType)}>";

    /// <summary>The addresses, what finds them, and whether one that may be missing is there.</summary>
    private void EmitEntryPoints(StringBuilder sb, Type t, string indent)
    {
        var all = EntryPoints(t);
        if (all.Length == 0) return;
        foreach (var one in all) sb.AppendLine($"{indent}private {Signature(one)} {one.Address};");
        var loader = Loader(t)!;
        var find = Esc(loader.GetParameters()[0].Name!);
        sb.AppendLine($"{indent}private void Initialize({FormatParameters(loader.GetParameters())})").AppendLine($"{indent}{{");
        foreach (var one in all)
        {
            var at = string.Join(" : ", one.Names.Select(named => (named.Condition is null ? "" : $"{named.Condition} && ") + $"{find}(\"{named.Name}\") is not 0 and var {(one.Names.Length > 1 ? "at" + Array.IndexOf(one.Names, named) : "at")} ? {(one.Names.Length > 1 ? "at" + Array.IndexOf(one.Names, named) : "at")}"));
            sb.AppendLine($"{indent}    {{ {one.Address} = ({Signature(one)})({at} : {(one.IsOptional ? "0" : $"throw new global::System.EntryPointNotFoundException(\"{one.Address}\")")}); }}");
        }
        sb.AppendLine($"{indent}}}");
        if (_table.Found.Contains(t.FullName ?? ""))
            sb.AppendLine($"{indent}internal nint AddressOf(string name) => name switch {{ {string.Concat(all.SelectMany(static one => one.Names, static (one, named) => (named.Name, one.Address)).DistinctBy(static named => named.Name).Select(static named => $"\"{named.Name}\" => (nint){named.Address}, "))}_ => 0 }};");
        foreach (var one in all)
        {
            EmittedMembers++;
            var m = one.Method;
            if (one.IsOptional) sb.AppendLine($"{indent}{GetMethodVisibility(m)} bool Is{m.Name}Available => {one.Address} != null;");
            var pinned = m.GetParameters().Where(static p => p.ParameterType.IsByRef || p.ParameterType.IsArray).ToArray();
            var given = string.Join(", ", m.GetParameters().Select(p => pinned.Contains(p) ? "at_" + p.Name : IsBoolean(p.ParameterType) ? $"{Esc(p.Name!)} ? 1 : 0" : Esc(p.Name!)));
            var call = $"{one.Address}({given}){(IsBoolean(m.ReturnType) ? " != 0" : "")}";
            var held = string.Concat(pinned.Select(p => $"fixed ({Native(p.ParameterType)} at_{p.Name} = {(p.ParameterType.IsByRef ? "&" : "")}{Esc(p.Name!)}) "));
            var missing = one.IsOptional ? $"if ({one.Address} == null) throw new global::System.EntryPointNotFoundException(\"{m.Name}\"); " : "";
            var body = held.Length + missing.Length == 0 ? $"=> {call};" : $"{{ {missing}{held}{(m.ReturnType.FullName == "System.Void" ? "" : "return ")}{call}; }}";
            sb.AppendLine($"{indent}{GetMethodVisibility(m)} {FormatType(m.ReturnType)} {Esc(m.Name)}({FormatParameters(m.GetParameters())}) {body}");
        }
    }

    /// <summary>Whether a member is written with the table: a function of it, or whether there is one.</summary>
    private bool IsOfTable(Type owner, MemberInfo member)
        => EntryPoints(owner) is { Length: > 0 } all && (member is MethodInfo m ? all.Any(one => one.Method == m) || m == Loader(owner) : all.Any(one => member.Name == $"Is{one.Method.Name}Available"));

    /// <summary>The constructor that only fills the table.</summary>
    private string? LoadingBody(Type owner, ConstructorInfo c)
        => EntryPoints(owner).Length > 0 && c.GetParameters() is [{ } find] && Loader(owner)!.GetParameters() is [{ } taken] && find.ParameterType == taken.ParameterType ? $"{{ Initialize({Esc(find.Name!)}); }}" : null;

    /// <summary>
    /// A method that says a function of the table for one object or with a text of .NET: <c>GenTexture()</c> is <c>GenTextures</c> for one,
    /// <c>DeleteTexture(x)</c> is <c>DeleteTextures</c> for it, <c>GetString</c> is the text <c>GetStringNative</c> gives, and
    /// <c>GetUniformLocationString</c> is <c>GetUniformLocation</c> with a text as its last argument.
    /// </summary>
    private string? OfTable(Type owner, MethodInfo m)
    {
        if (EntryPoints(owner) is not { Length: > 0 } all) return null;
        var ps = m.GetParameters();
        var given = string.Join(", ", ps.Select(static p => Esc(p.Name!)));
        bool returns = m.ReturnType.FullName != "System.Void";
        foreach (var f in all.Select(static one => one.Method))
        {
            var takes = f.GetParameters();
            if (f.Name == m.Name + "s" && takes is [{ ParameterType.FullName: "System.Int32" }, { ParameterType: { IsPointer: true } many }] && many.GetElementType() is { } of)
            {
                if (ps.Length == 0 && m.ReturnType == of) return $"{{ {FormatType(of)} one = 0; {f.Name}(1, &one); return one; }}";
                if (!returns && ps.Length == 1 && ps[0].ParameterType == of) return $"=> {f.Name}(1, &{given});";
            }
            if (m.ReturnType.FullName == "System.String" && f.ReturnType.FullName == "System.IntPtr" && (f.Name == m.Name + "Native" || f.Name == m.Name + "iNative")
                && takes.Select(static p => p.ParameterType).SequenceEqual(ps.Select(static p => p.ParameterType)))
                return $"=> global::System.Runtime.InteropServices.Marshal.PtrToStringAnsi({f.Name}({given}));";
            if (m.Name == f.Name + "String" && ps.Length == takes.Length && ps is [.. var before, { ParameterType.FullName: "System.String" } text] && takes[^1].ParameterType.FullName == "System.IntPtr"
                && before.Zip(takes).All(static pair => pair.First.ParameterType == pair.Second.ParameterType))
                return $"{{ fixed (byte* text = global::System.Text.Encoding.UTF8.GetBytes({Esc(text.Name!)} + '\\0')) {(returns ? "return " : "")}{f.Name}({string.Concat(before.Select(static p => Esc(p.Name!) + ", "))}(nint)text); }}";
        }
        return null;
    }

    /// <summary>
    /// What is said by a class whose work FerroUI does itself (<c>absent</c> of the table), where the metadata has no more than its members: it cannot
    /// be made, or not with the constructor that is named, and what it would do is not supported, with the reason. Without it a member would answer nothing, as if it had worked.
    /// A member of an interface that is named says so by itself: a class that has nothing of FerroUI's work does not say it again.
    /// </summary>
    private string? Absent(Type owner, ConstructorInfo? made = null) => NotSupported(_table.Absent.GetValueOrDefault(owner.FullName ?? "") ?? (made is null ? null : _table.Absent.GetValueOrDefault($"{owner.FullName}.{Signature(made)}")));
    private string? Absent(Type owner, string member) => NotSupported(_table.Absent.GetValueOrDefault($"{owner.FullName}.{member}"));
    private string? NotSupported(string? why) => why is null ? null : $"throw new global::System.NotSupportedException({FormatLiteral(why, typeof(string))})";
}
