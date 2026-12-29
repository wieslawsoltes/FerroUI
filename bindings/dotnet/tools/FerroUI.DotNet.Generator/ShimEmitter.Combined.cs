using System;
using System.Linq;
using System.Reflection;
using System.Text;

namespace FerroUI.DotNet.Generator;

/// <summary>What an application adds to a callback the platform of a window has, as the one Windows asks for the styles of a window: `Add…` and `Remove…` of a class
/// of `told`, for a property with a delegate that the interface there has. A platform of .NET has the callback itself. For the one of FerroUI they are combined
/// here, as long as the window lives, and FerroUI asks for them as long as there is one.</summary>
internal sealed partial class ShimEmitter
{
    private static readonly string[] Combinations = ["Add", "Remove"];

    /// <summary>The callbacks a class combines.</summary>
    private PropertyInfo[] Combined(Type t)
        => !_table.Told.TryGetValue(t.FullName ?? "", out var told) ? []
            : [.. told.Split('|').Select(static one => one.Split(' ')[1]).Distinct().SelectMany(by => t.Assembly.GetType(by)!.GetProperties()).Where(p => Combinations.All(does => Combining(t, does, p) != null))];

    private static MethodInfo? Combining(Type t, string does, PropertyInfo callback)
        => t.GetMethods().FirstOrDefault(m => m.IsStatic && m.Name == does + callback.Name && m.GetParameters() is [{ ParameterType: var pt }, { } given] && pt.FullName == ProjectionProfile.Current.Source.Namespace("Controls.TopLevel") && given.ParameterType == callback.PropertyType);

    /// <summary>The body of a method that adds a callback or takes one away.</summary>
    private string? Combines(Type t, MethodInfo m)
    {
        if (Combined(t).FirstOrDefault(p => Combinations.Any(does => m.Name == does + p.Name)) is not { } callback) return null;
        var (window, given, by) = (Esc(m.GetParameters()[0].Name!), Esc(m.GetParameters()[1].Name!), m.Name == "Add" + callback.Name ? '+' : '-');
        return $"{{ if ({window}.PlatformImpl is {FormatType(callback.DeclaringType!)} own) own.{callback.Name} {by}= {given}; else Give{callback.Name}({window}, (s_{callback.Name}.TryGetValue({window}, out var known) ? known : null) {by} {given}); }}";
    }

    /// <summary>What a class has for each callback it combines: those of the windows, what gives a window one, and what FerroUI calls.</summary>
    private void EmitCombined(StringBuilder sb, Type t, string indent)
    {
        foreach (var callback in Combined(t))
        {
            string type = FormatType(callback.PropertyType), name = callback.Name, function = "ferro_dotnet_top_level_" + AbiModel.Snake(name);
            var call = callback.PropertyType.GetMethod("Invoke")!;
            var ps = call.GetParameters();
            // What it changes lies there, and so do several answers.
            var several = call.ReturnType.IsGenericType ? call.ReturnType.GetGenericArguments() : [];
            var taken = ps.Select(p => p.ParameterType.IsByRef ? "byte*" : FormatType(p.ParameterType)).Concat(several.Length > 0 ? [FormatType(several[0]) + "*"] : []).ToArray();
            string returns = several.Length > 0 ? "void" : FormatType(call.ReturnType);
            var names = ps.Select(static p => Esc(p.Name!)).Concat(several.Length > 0 ? ["__answers"] : []).ToArray();
            var changed = ps.Where(static p => p.ParameterType.IsByRef).Select(static p => Esc(p.Name!)).ToArray();
            string asks = $"callback({string.Join(", ", ps.Select(static p => p.ParameterType.IsByRef ? $"ref __{p.Name}" : Esc(p.Name!)))})";
            string before = string.Concat(changed.Select(static one => $"bool __{one.TrimStart('@')} = *{one} != 0; ")), after = string.Concat(changed.Select(static one => $" *{one} = __{one.TrimStart('@')} ? (byte)1 : (byte)0;"));
            string does = several.Length > 0 ? $"({string.Join(", ", several.Select(static (_, at) => $"__answers[{at}]"))}) = {asks};{after}" : $"var __answer = {asks};{after} return __answer;";
            Binder!.Used.Add(function);
            sb.AppendLine($"{indent}private static readonly global::System.Runtime.CompilerServices.ConditionalWeakTable<global::{_profile.Source.Namespace("Controls.TopLevel")}, {type}> s_{name} = new();");
            sb.AppendLine($"{indent}private static void Give{name}(global::{_profile.Source.Namespace("Controls.TopLevel")} window, {type}? callback)");
            sb.AppendLine($"{indent}{{");
            sb.AppendLine($"{indent}    if (callback is null) s_{name}.Remove(window); else s_{name}.AddOrUpdate(window, callback);");
            sb.AppendLine($"{indent}    FerroAbi.Check(FerroAbi.{function}(window.FerroHandle, callback is null ? null : (void*)(delegate* unmanaged[Cdecl]<nint, {string.Join(", ", taken)}, {returns}>)&On{name}));");
            sb.AppendLine($"{indent}}}");
            sb.AppendLine($"{indent}[global::System.Runtime.InteropServices.UnmanagedCallersOnly(CallConvs = [typeof(global::System.Runtime.CompilerServices.CallConvCdecl)])]");
            sb.AppendLine($"{indent}private static {returns} On{name}(nint __window, {string.Join(", ", taken.Zip(names, static (kind, one) => $"{kind} {one}"))})");
            sb.AppendLine($"{indent}{{");
            sb.AppendLine($"{indent}    try {{ if (global::{_profile.Source.BaseObjectFullName}.At(__window) is global::{_profile.Source.Namespace("Controls.TopLevel")} window && s_{name}.TryGetValue(window, out var callback)) {{ {before}{does} }} }}");
            sb.AppendLine($"{indent}    catch (global::System.Exception e) {{ global::FerroUI.DotNet.Interop.FerroElementBridge.Failed(e); }}");
            if (several.Length == 0) sb.AppendLine($"{indent}    return default;");
            sb.AppendLine($"{indent}}}");
        }
    }
}
