using System;
using System.Collections.Generic;
using System.Linq;
using System.Reflection;
using System.Text;

namespace FerroUI.DotNet.Generator;

/// <summary>The members of the automation peers a class of an application overrides, and those of the patterns.</summary>
internal sealed partial class ShimEmitter
{
    private string Peers => _profile.Source.Namespace("Automation.Peers");
    private string Patterns => _profile.Source.Namespace("Automation.Provider");

    /// <summary>The peers of FerroUI that are only bases, and the members of all, by their names in <c>PeerKind</c> and <c>PeerMember</c>.</summary>
    public RuntimeKernelIndex PeerNumbers { get; init; } = new();

    /// <summary>How the peer of FerroUI is made that an object of a class of peers has, and what it hears of its control. The function is that of the class,
    /// so that a program has the peers it uses.</summary>
    private void EmitPeerKind(StringBuilder sb, Type t, string indent)
    {
        if (t.Name == "AutomationPeer" || !AbiBinder.IsPeer(t)) return;
        var makes = PeerNumbers.ExplicitMembers.Contains($"{Peers}.PeerKind::V:{t.Name}") ? $"global::FerroUI.DotNet.Interop.FerroImports.PeerNew((int)global::{Peers}.PeerKind.{t.Name}, " : Binder?.MakesPeer(t) is { } function ? $"FerroAbi.{function}(" : null;
        if (makes is null) return;
        sb.AppendLine($"{indent}private protected override unsafe int New(ulong owner, ulong* made) => {makes}owner, made);");
        if (!t.IsAbstract) sb.AppendLine($"{indent}private protected override bool IsOfApplication => GetType() != typeof({FormatType(t)});");
        // A member that hears the control, which a class of an application overrides.
        if (t.GetMethod("OwnerPropertyChanged", BindingFlags.Instance | BindingFlags.NonPublic | BindingFlags.DeclaredOnly) is { IsFamily: true } hears && hears.Attributes.HasFlag(MethodAttributes.NewSlot)
            && !_kernel.ExplicitMembers.Contains($"{t.FullName}::M:HearOwner`0()"))
            sb.AppendLine($"{indent}private protected override void HearOwner() => Owner.PropertyChanged += OwnerPropertyChanged;");
    }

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
            var r when r == _profile.Source.Namespace("Rect") => $"=> AreaOf({call});",
            _ when returned.IsEnum => $"=> ({FormatType(returned)}){call}.Whole;",
            _ when returned is { Name: "Nullable`1", GenericTypeArguments: [{ IsEnum: true } known] } => $"=> {call} is {{ Whole: >= 0 and var known }} ? ({FormatType(known)})known : null;",
            _ when returned.IsGenericType => $"=> PeersOf({call})!;",
            _ => $"=> Take((ulong){call}.Whole){(returned.IsInterface ? $" as {FormatType(returned)}" : "")};",
        };
    }
}
