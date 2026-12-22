using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Reflection.Metadata;
using System.Reflection.PortableExecutable;
using System.Security.Cryptography;
using System.Text;

namespace FerroUI.Avalonia.ApiCompat;

/// <summary>
/// Automated binary & API compatibility verifier comparing compiled `FerroUI.Avalonia`
/// assemblies (`ref/` and `lib/`) against official upstream Avalonia 12.2.1 assemblies.
/// Verifies: AssemblyName, AssemblyVersion, PublicKeyToken, TypeForwardedTo, and 100.00%
/// of public & protected types, inheritance chains, interfaces, generic parameters,
/// constructors, methods, properties, events, fields, and enum values. Of a member both have it compares what source
/// code says of it too: the names and defaults of its parameters, who may call and override it, and constants.
/// </summary>
internal static class Program
{
    private static int Main(string[] args)
    {
        string? baselineDir = null;
        string? targetDir = null;
        string? reportPath = null;
        string prefix = "Avalonia";
        bool checkStrongName = true;
        var skipAssemblies = new HashSet<string>(StringComparer.OrdinalIgnoreCase);

        for (int i = 0; i < args.Length; i++)
        {
            static string NextArg(string[] a, ref int idx, string opt)
            {
                if (idx + 1 >= a.Length) throw new ArgumentException($"Missing value for {opt}");
                return a[++idx];
            }
            switch (args[i])
            {
                case "--baseline": baselineDir = NextArg(args, ref i, "--baseline"); break;
                case "--target": targetDir = NextArg(args, ref i, "--target"); break;
                case "--report": reportPath = NextArg(args, ref i, "--report"); break;
                case "--prefix": prefix = NextArg(args, ref i, "--prefix"); break;
                case "--no-strong-name": checkStrongName = false; break;
                case "--skip":
                    foreach (var s in NextArg(args, ref i, "--skip").Split(',', StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries))
                        skipAssemblies.Add(s);
                    break;
                default:
                    Console.Error.WriteLine($"Unknown argument: {args[i]}");
                    return 2;
            }
        }

        if (baselineDir is null || targetDir is null)
        {
            Console.Error.WriteLine("Usage: FerroUI.Avalonia.ApiCompat --baseline <dir> --target <dir> [--prefix Avalonia|SkiaSharp] [--report <json>] [--skip a,b]");
            return 2;
        }

        var baselineDlls = CollectAssemblies(baselineDir);
        var targetDlls = CollectAssemblies(targetDir);

        var coreDir = Path.GetDirectoryName(typeof(object).Assembly.Location)!;
        var coreDlls = Directory.GetFiles(coreDir, "*.dll");

        var baseResolver = new PathAssemblyResolver(coreDlls.Concat(baselineDlls.Values).Distinct(StringComparer.OrdinalIgnoreCase));
        var targetResolverPaths = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
        foreach (var p in coreDlls)
            targetResolverPaths[Path.GetFileNameWithoutExtension(p)] = p;
        foreach (var (name, p) in baselineDlls)
            targetResolverPaths.TryAdd(name, p);
        foreach (var (name, p) in targetDlls)
            targetResolverPaths[name] = p;
        var targetResolver = new PathAssemblyResolver(targetResolverPaths.Values);

        using var baseMlc = new MetadataLoadContext(baseResolver, "System.Private.CoreLib");
        using var targetMlc = new MetadataLoadContext(targetResolver, "System.Private.CoreLib");

        int totalAssemblies = 0;
        int totalTypes = 0, matchedTypes = 0;
        int totalMembers = 0, matchedMembers = 0;
        int totalIdentityChecks = 0, passedIdentityChecks = 0;
        var issues = new List<string>();
        var perAssembly = new List<object>();

        foreach (var (asmName, basePath) in baselineDlls.OrderBy(kv => kv.Key, StringComparer.Ordinal))
        {
            if (!string.IsNullOrEmpty(prefix) && !asmName.StartsWith(prefix, StringComparison.Ordinal))
                continue;
            if (skipAssemblies.Contains(asmName))
                continue;
            if (!targetDlls.TryGetValue(asmName, out var targetPath))
            {
                issues.Add($"[MISSING ASSEMBLY] {asmName}");
                continue;
            }

            totalAssemblies++;
            var baseId = ReadIdentity(basePath);
            var targetId = ReadIdentity(targetPath);

            totalIdentityChecks += 3;
            bool nameOk = baseId.Name == targetId.Name;
            bool verOk = baseId.Version == targetId.Version;
            bool pktOk = !checkStrongName || baseId.PublicKeyToken == targetId.PublicKeyToken;
            if (nameOk) passedIdentityChecks++; else issues.Add($"[{asmName}] Name mismatch: {targetId.Name} != {baseId.Name}");
            if (verOk) passedIdentityChecks++; else issues.Add($"[{asmName}] Version mismatch: {targetId.Version} != {baseId.Version}");
            if (pktOk) passedIdentityChecks++; else issues.Add($"[{asmName}] PublicKeyToken mismatch: {targetId.PublicKeyToken} != {baseId.PublicKeyToken}");

            var baseAsm = baseMlc.LoadFromAssemblyPath(basePath);
            var targetAsm = targetMlc.LoadFromAssemblyPath(targetPath);

            var baseTypes = GetVisibleTypes(baseAsm).ToDictionary(GetTypeKey, t => t, StringComparer.Ordinal);
            var targetTypes = GetVisibleTypes(targetAsm).ToDictionary(GetTypeKey, t => t, StringComparer.Ordinal);

            int asmTypes = 0, asmMatchedTypes = 0;
            int asmMembers = 0, asmMatchedMembers = 0;
            int asmIssuesBefore = issues.Count;

            foreach (var (tKey, bt) in baseTypes.OrderBy(k => k.Key, StringComparer.Ordinal))
            {
                asmTypes++;
                totalTypes++;
                if (!targetTypes.TryGetValue(tKey, out var tt))
                {
                    issues.Add($"[{asmName}] Missing type: {tKey}");
                    continue;
                }
                asmMatchedTypes++;
                matchedTypes++;

                // Base type check
                var bBase = bt.BaseType is null ? "" : TypeSig(bt.BaseType);
                var tBase = tt.BaseType is null ? "" : TypeSig(tt.BaseType);
                if (bBase != tBase)
                {
                    issues.Add($"[{asmName}] BaseType mismatch on {tKey}: target={tBase} expected={bBase}");
                }

                // Interface check (public/protected interfaces only — internal interfaces are not part of binary/API contract)
                var bIfaces = bt.GetInterfaces().Where(IsInterfaceVisible).Select(TypeSig).ToHashSet(StringComparer.Ordinal);
                var tIfaces = tt.GetInterfaces().Where(IsInterfaceVisible).Select(TypeSig).ToHashSet(StringComparer.Ordinal);
                foreach (var bi in bIfaces.Where(x => !tIfaces.Contains(x)))
                {
                    issues.Add($"[{asmName}] Missing interface {bi} on {tKey}");
                }

                // Member checks
                var bMembers = GetVisibleMembers(bt);
                var tMembers = GetVisibleMembers(tt).DistinctBy(static m => m.Signature).ToDictionary(static m => m.Signature, static m => m.Said, StringComparer.Ordinal);
                if (SaidOf(bt) is var bSaid && SaidOf(tt) is var tSaid && bSaid != tSaid) issues.Add($"[{asmName}] Differs: {tKey}: target={tSaid} expected={bSaid}");
                foreach (var (sig, said) in bMembers)
                {
                    asmMembers++;
                    totalMembers++;
                    if (tMembers.TryGetValue(sig, out var own))
                    {
                        if (own != said) issues.Add($"[{asmName}] Differs on {tKey}: {sig}: target={own} expected={said}");
                        asmMatchedMembers++;
                        matchedMembers++;
                    }
                    else
                    {
                        issues.Add($"[{asmName}] Missing member on {tKey}: {sig}");
                    }
                }
            }

            // Forwarded types check
            foreach (var fwd in baseId.ForwardedTypes)
            {
                asmTypes++;
                totalTypes++;
                if (targetId.ForwardedTypes.Contains(fwd))
                {
                    asmMatchedTypes++;
                    matchedTypes++;
                }
                else
                {
                    issues.Add($"[{asmName}] Missing TypeForwardedTo: {fwd}");
                }
            }

            double typePct = asmTypes == 0 ? 100.0 : 100.0 * asmMatchedTypes / asmTypes;
            double memPct = asmMembers == 0 ? 100.0 : 100.0 * asmMatchedMembers / asmMembers;
            Console.WriteLine($"{asmName,-32} v{targetId.Version,-10} pkt={targetId.PublicKeyToken,-16} Types={asmMatchedTypes,4}/{asmTypes,-4} ({typePct,6:F2}%) Members={asmMatchedMembers,5}/{asmMembers,-5} ({memPct,6:F2}%) Issues={issues.Count - asmIssuesBefore}");
            perAssembly.Add(new
            {
                assembly = asmName,
                version = targetId.Version,
                publicKeyToken = targetId.PublicKeyToken,
                identityMatch = nameOk && verOk && pktOk,
                typesMatched = asmMatchedTypes,
                typesTotal = asmTypes,
                membersMatched = asmMatchedMembers,
                membersTotal = asmMembers,
                issueCount = issues.Count - asmIssuesBefore,
            });
        }

        double totalTypePct = totalTypes == 0 ? 100.0 : 100.0 * matchedTypes / totalTypes;
        double totalMemPct = totalMembers == 0 ? 100.0 : 100.0 * matchedMembers / totalMembers;
        Console.WriteLine();
        Console.WriteLine($"TOTAL: {totalAssemblies} assemblies | Identity {passedIdentityChecks}/{totalIdentityChecks} | Types {matchedTypes}/{totalTypes} ({totalTypePct:F2}%) | Members {matchedMembers}/{totalMembers} ({totalMemPct:F2}%) | Issues: {issues.Count}");

        if (issues.Count > 0)
        {
            Console.WriteLine($"First {Math.Min(40, issues.Count)} issues:");
            foreach (var issue in issues.Take(40))
                Console.WriteLine("  " + issue);
        }

        if (reportPath is not null)
        {
            Directory.CreateDirectory(Path.GetDirectoryName(Path.GetFullPath(reportPath))!);
            var json = System.Text.Json.JsonSerializer.Serialize(new
            {
                assembliesChecked = totalAssemblies,
                identityPassed = passedIdentityChecks,
                identityTotal = totalIdentityChecks,
                typesMatched = matchedTypes,
                typesTotal = totalTypes,
                typeParityPercent = Math.Round(totalTypePct, 4),
                membersMatched = matchedMembers,
                membersTotal = totalMembers,
                memberParityPercent = Math.Round(totalMemPct, 4),
                issueCount = issues.Count,
                sampleIssues = issues.Take(100).ToArray(),
                assemblies = perAssembly,
            }, new System.Text.Json.JsonSerializerOptions { WriteIndented = true });
            File.WriteAllText(reportPath, json);
        }

        return issues.Count == 0 ? 0 : 1;
    }

    private static Dictionary<string, string> CollectAssemblies(string rootDir)
    {
        var map = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
        // Prefer lib/ (full runtime public API surface) when both ref/ and lib/ exist in a tree.
        foreach (var dll in Directory.GetFiles(rootDir, "*.dll", SearchOption.AllDirectories).OrderBy(x => x))
        {
            if (dll.Contains("/obj/", StringComparison.Ordinal) || dll.Contains("\\obj\\", StringComparison.Ordinal))
                continue;
            var name = Path.GetFileNameWithoutExtension(dll);
            if (!map.ContainsKey(name)
                || dll.Contains("/lib/", StringComparison.Ordinal)
                || dll.Contains("\\lib\\", StringComparison.Ordinal))
                map[name] = dll;
        }
        return map;
    }

    private sealed record AssemblyId(string Name, string Version, string PublicKeyToken, HashSet<string> ForwardedTypes);

    private static AssemblyId ReadIdentity(string path)
    {
        using var fs = File.OpenRead(path);
        using var pe = new PEReader(fs);
        var mr = pe.GetMetadataReader();
        var def = mr.GetAssemblyDefinition();
        var pk = mr.GetBlobBytes(def.PublicKey);
        string pkt = "null";
        if (pk.Length > 0)
        {
            var hash = SHA1.HashData(pk);
            pkt = Convert.ToHexString(hash.Skip(hash.Length - 8).Reverse().ToArray()).ToLowerInvariant();
        }
        var fwds = new HashSet<string>(StringComparer.Ordinal);
        foreach (var eh in mr.ExportedTypes)
        {
            var et = mr.GetExportedType(eh);
            if (et.IsForwarder)
                fwds.Add($"{mr.GetString(et.Namespace)}.{mr.GetString(et.Name)}");
        }
        return new AssemblyId(mr.GetString(def.Name), def.Version.ToString(), pkt, fwds);
    }

    private static IEnumerable<Type> GetVisibleTypes(Assembly asm)
    {
        Type[] types;
        try { types = asm.GetTypes(); }
        catch (ReflectionTypeLoadException ex) { types = ex.Types.Where(t => t != null).ToArray()!; }

        foreach (var t in types)
        {
            if (!IsTypeVisible(t)) continue;
            if (IsCompilerGenerated(t)) continue;
            if (t.Namespace?.StartsWith("CompiledAvaloniaXaml", StringComparison.Ordinal) == true) continue;
            yield return t;
        }
    }

    private static bool IsTypeVisible(Type t)
    {
        if (t.IsPublic) return true;
        if (t.IsNestedPublic || t.IsNestedFamily || t.IsNestedFamORAssem)
            return t.DeclaringType is not null && IsTypeVisible(t.DeclaringType);
        return false;
    }

    private static bool IsInterfaceVisible(Type t)
    {
        if (t.IsGenericType)
        {
            if (!IsTypeVisible(t.GetGenericTypeDefinition())) return false;
            return t.GetGenericArguments().All(a => a.IsGenericParameter || IsInterfaceVisible(a));
        }
        return IsTypeVisible(t);
    }

    private static bool IsCompilerGenerated(MemberInfo m)
    {
        if (m.Name.Contains('<') || m.Name.Contains('$')) return true;
        try
        {
            return m.CustomAttributes.Any(a => a.AttributeType.FullName == "System.Runtime.CompilerServices.CompilerGeneratedAttribute");
        }
        catch { return false; }
    }

    private static string GetTypeKey(Type t)
    {
        if (t.IsNested && t.DeclaringType is not null)
            return GetTypeKey(t.DeclaringType) + "+" + t.Name;
        return string.IsNullOrEmpty(t.Namespace) ? t.Name : $"{t.Namespace}.{t.Name}";
    }

    private static string TypeSig(Type t)
    {
        if (t.IsByRef) return TypeSig(t.GetElementType()!) + "&";
        if (t.IsPointer) return TypeSig(t.GetElementType()!) + "*";
        if (t.IsArray) return TypeSig(t.GetElementType()!) + (t.GetArrayRank() == 1 ? "[]" : $"[{new string(',', t.GetArrayRank() - 1)}]");
        if (t.IsGenericParameter) return (t.DeclaringMethod != null ? "!!" : "!") + t.GenericParameterPosition;
        if (t.IsGenericType)
        {
            var def = t.GetGenericTypeDefinition();
            var args = string.Join(",", t.GetGenericArguments().Select(TypeSig));
            return $"{GetTypeKey(def)}<{args}>";
        }
        return GetTypeKey(t);
    }

    /// <summary>What a type is for those that derive from it or copy it with other values.</summary>
    private static string SaidOf(Type t)
        => string.Join(' ', new[] { t.IsAbstract ? "abstract" : "", t.IsSealed ? "sealed" : "", t.GetMethods().Any(static m => m.Name == "<Clone>$") ? "record" : "" }
            .Concat(t.GetGenericArguments().Where(static a => a.IsGenericParameter).Select(Constraints)).Where(static word => word.Length > 0));

    private static string Constraints(Type parameter)
        => $"{parameter.GenericParameterAttributes & (GenericParameterAttributes.VarianceMask | GenericParameterAttributes.SpecialConstraintMask)}:{string.Join("&", parameter.GetGenericParameterConstraints().Select(TypeSig).Order(StringComparer.Ordinal))}";

    /// <summary>Who may call a method and override it, and the parameters as a caller names them or leaves them out.</summary>
    private static string SaidOf(MethodBase m)
        => $"{Access(m)}{(m.IsAbstract ? " abstract" : "")}{(m.IsVirtual && !m.IsFinal && !m.DeclaringType!.IsSealed ? " virtual" : "")} ({string.Join(", ", m.GetParameters().Select(static p => $"{(p.IsOut ? "out " : "")}{p.Name}{(p.HasDefaultValue ? $" = {p.RawDefaultValue ?? "null"}" : "")}"))})"
            + (m.IsGenericMethod ? string.Join(' ', m.GetGenericArguments().Select(Constraints)) : "");

    private static string Access(MethodBase? m) => m switch { null => "", { IsPublic: true } => "public", { IsFamily: true } => "protected", { IsFamilyOrAssembly: true } => "protected internal", _ => "" };

    private static List<(string Signature, string Said)> GetVisibleMembers(Type t)
    {
        var list = new List<(string, string)>();
        const BindingFlags flags = BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance | BindingFlags.Static | BindingFlags.DeclaredOnly;

        foreach (var c in t.GetConstructors(flags))
        {
            if (!(c.IsPublic || c.IsFamily || c.IsFamilyOrAssembly)) continue;
            if (IsCompilerGenerated(c)) continue;
            var ps = string.Join(",", c.GetParameters().Select(p => TypeSig(p.ParameterType)));
            list.Add(($"ctor({ps})", SaidOf(c)));
        }

        foreach (var m in t.GetMethods(flags))
        {
            if (!(m.IsPublic || m.IsFamily || m.IsFamilyOrAssembly)) continue;
            if (IsCompilerGenerated(m)) continue;
            if (m.IsSpecialName && (m.Name.StartsWith("get_", StringComparison.Ordinal) || m.Name.StartsWith("set_", StringComparison.Ordinal) || m.Name.StartsWith("add_", StringComparison.Ordinal) || m.Name.StartsWith("remove_", StringComparison.Ordinal)))
                continue;
            var ga = m.IsGenericMethod ? $"`{m.GetGenericArguments().Length}" : "";
            var ps = string.Join(",", m.GetParameters().Select(p => TypeSig(p.ParameterType)));
            list.Add(($"method {(m.IsStatic ? "static " : "")}{TypeSig(m.ReturnType)} {m.Name}{ga}({ps})", SaidOf(m)));
        }

        foreach (var p in t.GetProperties(flags))
        {
            var g = p.GetGetMethod(true);
            var s = p.GetSetMethod(true);
            bool gVis = g is not null && (g.IsPublic || g.IsFamily || g.IsFamilyOrAssembly);
            bool sVis = s is not null && (s.IsPublic || s.IsFamily || s.IsFamilyOrAssembly);
            if (!gVis && !sVis) continue;
            var idx = p.GetIndexParameters();
            var idxSig = idx.Length == 0 ? "" : $"[{string.Join(",", idx.Select(x => TypeSig(x.ParameterType)))}]";
            list.Add(($"prop {TypeSig(p.PropertyType)} {p.Name}{idxSig} {{{(gVis ? "g" : "")}{(sVis ? "s" : "")}}}", $"{Access(g)}/{Access(s)}{(sVis && s!.ReturnParameter.GetRequiredCustomModifiers().Any(static one => one.Name == "IsExternalInit") ? " init" : "")}"));
        }

        foreach (var e in t.GetEvents(flags))
        {
            var a = e.GetAddMethod(true);
            if (a is null || !(a.IsPublic || a.IsFamily || a.IsFamilyOrAssembly)) continue;
            list.Add(($"event {TypeSig(e.EventHandlerType!)} {e.Name}", Access(a)));
        }

        foreach (var f in t.GetFields(flags))
        {
            if (!(f.IsPublic || f.IsFamily || f.IsFamilyOrAssembly)) continue;
            if (f.IsSpecialName) continue;
            if (IsCompilerGenerated(f)) continue;
            if (t.IsEnum)
                list.Add(($"enum {f.Name}={f.GetRawConstantValue()}", ""));
            else
                list.Add(($"field {(f.IsStatic ? "static " : "")}{TypeSig(f.FieldType)} {f.Name}", $"{(f.IsPublic ? "public" : "protected")}{(f.IsInitOnly ? " readonly" : "")}{(f.IsLiteral ? $" const {f.GetRawConstantValue() ?? "null"}" : "")}"));
        }

        return list;
    }
}
