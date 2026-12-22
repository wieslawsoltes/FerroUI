using System;
using System.Collections.Generic;
using System.Linq;
using System.Reflection;
using System.Text;

namespace FerroUI.Avalonia.Generator;

/// <summary>The members of the automation peers a class of an application overrides, and those of the patterns.</summary>
internal sealed partial class ShimEmitter
{
    private const string Peers = "Avalonia.Automation.Peers", Patterns = "Avalonia.Automation.Provider";

    /// <summary>The peers of FerroUI and their members, by their names in <c>PeerKind</c> and <c>PeerMember</c>.</summary>
    public RuntimeKernelIndex PeerNumbers { get; init; } = new();

    /// <summary>The class of FerroUI an object of a class of peers has, and what it hears of its control.</summary>
    private void EmitPeerKind(StringBuilder sb, Type t, string indent)
    {
        if (t.Name == "AutomationPeer" || !AbiBinder.IsPeer(t) || !PeerNumbers.ExplicitMembers.Contains($"{Peers}.PeerKind::V:{t.Name}")) return;
        sb.AppendLine($"{indent}private protected override global::{Peers}.PeerKind Kind => global::{Peers}.PeerKind.{t.Name};");
        if (!t.IsAbstract) sb.AppendLine($"{indent}private protected override bool IsOfApplication => GetType() != typeof({FormatType(t)});");
        // A member that hears the control, which a class of an application overrides.
        if (t.GetMethod("OwnerPropertyChanged", BindingFlags.Instance | BindingFlags.NonPublic | BindingFlags.DeclaredOnly) is { IsFamily: true } hears && hears.Attributes.HasFlag(MethodAttributes.NewSlot)
            && !_kernel.ExplicitMembers.Contains($"{t.FullName}::M:HearOwner`0()"))
            sb.AppendLine($"{indent}private protected override void HearOwner() => Owner.PropertyChanged += OwnerPropertyChanged;");
    }

    /// <summary>Whether a member does what a pattern asks for: it may refuse.</summary>
    private static bool IsOfPattern(Type owner, MethodInfo m)
        => AbiBinder.IsPeer(owner) && m.ReturnType.FullName == "System.Void" && (m.DeclaringType!.Namespace == Patterns || owner.GetInterfaces().Any(i => i.Namespace == Patterns && i.GetMethod(m.Name) != null));

    /// <summary>The body of a member of a peer that FerroUI has under a number (<c>PeerMember</c>): a member of the peer has its own name there, one of a
    /// pattern that of the pattern before it.</summary>
    private string? OfPeer(Type owner, MemberInfo member, Type returned, ParameterInfo[] taken)
    {
        if (!AbiBinder.IsPeer(owner)) return null;
        var patterns = member.DeclaringType is { IsInterface: true } own ? [own] : owner.GetInterfaces().Where(i => i.Namespace == Patterns && i.GetMember(member.Name).Length > 0);
        var number = patterns.Select(pattern => pattern.Name[1..] + member.Name).Prepend(member.Name).FirstOrDefault(name => PeerNumbers.ExplicitMembers.Contains($"{Peers}.PeerMember::V:{name}"));
        if (number is null) return null;
        // One text, one peer, or up to two numbers.
        var given = taken is [{ ParameterType.FullName: "System.String" } text] ? $", Of({Esc(text.Name!)})"
            : taken is [{ } peer] && AbiBinder.IsPeer(peer.ParameterType) ? $", new() {{ Whole = (long)({Esc(peer.Name!)}?.FerroHandle ?? 0) }}"
            : taken.Length == 0 ? "" : $", new() {{ {string.Join(", ", taken.Select(static (p, at) => $"{(at == 0 ? "X" : "Y")} = {(p.ParameterType.IsEnum ? "(double)" : "")}{Esc(p.Name!)}"))} }}";
        var call = $"Core(global::{Peers}.PeerMember.{number}{given})";
        return returned.FullName switch
        {
            "System.Void" => $"=> {call};",
            "System.Boolean" => $"=> {call}.Whole != 0;",
            "System.String" => $"=> TextOf({call})!;",
            "System.Double" => $"=> {call}.X;",
            "System.Int32" => $"=> (int){call}.Whole;",
            "Avalonia.Rect" => $"=> AreaOf({call});",
            _ when returned.IsEnum => $"=> ({FormatType(returned)}){call}.Whole;",
            _ when returned is { Name: "Nullable`1", GenericTypeArguments: [{ IsEnum: true } known] } => $"=> {call} is {{ Whole: >= 0 and var known }} ? ({FormatType(known)})known : null;",
            _ when returned.IsGenericType => $"=> PeersOf({call})!;",
            _ => $"=> Take((ulong){call}.Whole){(returned.IsInterface ? $" as {FormatType(returned)}" : "")};",
        };
    }
}
