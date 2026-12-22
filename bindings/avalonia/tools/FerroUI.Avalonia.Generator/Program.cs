using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Reflection.Metadata;
using System.Reflection.PortableExecutable;

namespace FerroUI.Avalonia.Generator;

/// <summary>
/// Entry point for the FerroUI.Avalonia automatic 100% API shim generator:
/// 1. Reads `bindings/model/ferroui-api.json`; its numbers (`FerroIds.g.cs`) are written by `scripts/generate_avalonia_ids.py`.
/// 2. Generates `FerroCrates.g.cs` from `bindings/avalonia/model/ferroui-crates.json` (all 184 FerroUI crates).
/// 3. Generates 100.00% public & protected C# API shim partial files + assembly metadata for every
///    Avalonia 12.2.1 assembly, merging cleanly with handcrafted Runtime Kernel files.
/// </summary>
internal static class Program
{
    private static readonly string[] TargetAssemblies =
    [
        "Avalonia.MicroCom",
        "Avalonia.Remote.Protocol",
        "Avalonia.Base",
        "Avalonia.Controls",
        "Avalonia.Markup",
        "Avalonia.Markup.Xaml",
        "Avalonia.Dialogs",
        "Avalonia.DesignerSupport",
        "Avalonia.Metal",
        "Avalonia.OpenGL",
        "Avalonia.Vulkan",
        "Avalonia",
        "Avalonia.HarfBuzz",
        "Avalonia.Skia",
        "Avalonia.FreeDesktop",
        "Avalonia.FreeDesktop.AtSpi",
        "Avalonia.X11",
        "Avalonia.Wayland",
        "Avalonia.Win32.Automation",
        "Avalonia.Win32",
        "Avalonia.Native",
        "Avalonia.Desktop",
        "Avalonia.Headless",
        "Avalonia.LinuxFramebuffer",
        "Avalonia.Browser",
        "Avalonia.Themes.Fluent",
        "Avalonia.Themes.Simple",
        "Avalonia.Fonts.Inter",
        "Avalonia.Controls.ColorPicker",
    ];

    private static int Main(string[] args)
    {
        string? upstreamDir = null;
        string? repoRoot = null;
        string? skiaDll = null;
        bool checkOnly = false;
        bool cratesOnly = false;
        bool factsOnly = Environment.GetEnvironmentVariable("FACTS") == "1";
        string? attributesOf = null;
        string? fullModel = null;
        bool reportOnly = false;
        // For each linked file whether the generator writes all it declares, or what it would have to guess.
        string? linkedReport = Environment.GetEnvironmentVariable("LINKED");

        for (int i = 0; i < args.Length; i++)
        {
            switch (args[i])
            {
                case "--upstream": upstreamDir = args[++i]; break;
                case "--repo": repoRoot = args[++i]; break;
                case "--skia": skiaDll = args[++i]; break;
                case "--check": checkOnly = true; break;
                case "--crates-only": cratesOnly = true; break;
                case "--facts": factsOnly = true; break;
                case "--full-model": fullModel = args[++i]; break;
                case "--bind-report": fullModel = args[++i]; reportOnly = true; break;
                case "--check-attributes": attributesOf = args[++i]; break;
                case "--check-references": return ReferenceCheck.Run(args[++i], upstreamDir);
                default:
                    Console.Error.WriteLine($"Unknown argument: {args[i]}");
                    return 2;
            }
        }

        repoRoot ??= Path.GetFullPath(Path.Combine(AppContext.BaseDirectory, "..", "..", "..", "..", "..", ".."));

        var factsPath = Path.Combine(repoRoot, "bindings", "avalonia", "model", "avalonia-properties.json");
        if (factsOnly)
        {
            var read = PropertyFacts.Read(Path.GetFullPath(upstreamDir!), TargetAssemblies);
            File.WriteAllText(factsPath, read.ToJson());
            Console.WriteLine($"{read.Properties.Count} properties, {read.Overrides.Sum(o => o.Value.Count)} overridden defaults, {read.Unknown.Count} not known: {factsPath}");
            return 0;
        }
        if (attributesOf != null)
        {
            var (official, ours) = (CollectAssemblies(Path.GetFullPath(upstreamDir!)), CollectAssemblies(Path.GetFullPath(attributesOf)));
            var framework = Directory.GetFiles(Path.GetDirectoryName(typeof(object).Assembly.Location)!, "*.dll");
            using var first = new MetadataLoadContext(new PathAssemblyResolver(framework.Concat(official.Values).Distinct(StringComparer.OrdinalIgnoreCase)), "System.Private.CoreLib");
            using var second = new MetadataLoadContext(new PathAssemblyResolver(framework.Concat(ours.Values).Distinct(StringComparer.OrdinalIgnoreCase)), "System.Private.CoreLib");
            int missing = 0;
            foreach (var name in TargetAssemblies)
                if (official.TryGetValue(name, out var one) && ours.TryGetValue(name, out var other))
                    missing += AttributeCheck.Run(first.LoadFromAssemblyPath(one), second.LoadFromAssemblyPath(other));
            Console.WriteLine($"{missing} attributes are missing.");
            return missing == 0 ? 0 : 1;
        }
        var facts = PropertyFacts.Load(factsPath);

        if (cratesOnly)
        {
            var avRoot = Path.Combine(repoRoot, "bindings", "avalonia");
            var cratesIn = Path.Combine(avRoot, "model", "ferroui-crates.json");
            var cratesOutOnly = Path.Combine(avRoot, "src", "FerroUI.Avalonia.Crates", "Generated", "FerroCrates.g.cs");
            int cratesStale = 0;
            if (!checkOnly)
            {
                CrateCatalogEmitter.Emit(cratesIn, cratesOutOnly);
                Console.WriteLine($"Generated {cratesOutOnly}");
            }
            else
            {
                var tmp = Path.GetTempFileName();
                CrateCatalogEmitter.Emit(cratesIn, tmp);
                var expected = File.ReadAllText(tmp);
                File.Delete(tmp);
                WriteOrCheck(cratesOutOnly, expected, true, ref cratesStale);
                if (cratesStale > 0) return 1;
            }
            return 0;
        }

        if (skiaDll is not null)
        {
            return GenerateSkiaSharp(repoRoot, skiaDll, checkOnly);
        }

        if (upstreamDir is null)
        {
            Console.Error.WriteLine("Usage: FerroUI.Avalonia.Generator --upstream <avalonia-dlls-dir> [--repo <ferroui-root>] [--check] | --skia <SkiaSharp.dll> | --crates-only [--repo <ferroui-root>] [--check]");
            return 2;
        }

        var avaloniaRoot = Path.Combine(repoRoot, "bindings", "avalonia");
        var modelPath = Path.Combine(repoRoot, "bindings", "model", "ferroui-api.json");
        var cratesJson = Path.Combine(avaloniaRoot, "model", "ferroui-crates.json");

        var ferroModel = FerroApiModel.Load(modelPath);
        int staleCount = 0;

        // 2. Emit FerroPublicKeys.g.cs (exact hex public key blobs for InternalsVisibleTo)
        var keysOut = Path.Combine(avaloniaRoot, "src", "FerroUI.Avalonia.Interop", "Generated", "FerroPublicKeys.g.cs");
        var pkHex = Convert.ToHexString(File.ReadAllBytes(Path.Combine(avaloniaRoot, "keys", "AvaloniaPublicKey.snk"))).ToLowerInvariant();
        var rpHex = Convert.ToHexString(File.ReadAllBytes(Path.Combine(avaloniaRoot, "keys", "AvaloniaRemoteProtocolPublicKey.snk"))).ToLowerInvariant();
        var keysCode = $$"""
            // <auto-generated/>
            namespace FerroUI.Avalonia.Interop;

            public static class FerroPublicKeys
            {
                public const string Avalonia = "{{pkHex}}";
                public const string AvaloniaRemoteProtocol = "{{rpHex}}";
            }
            """;
        WriteOrCheck(keysOut, keysCode + "\n", checkOnly, ref staleCount);

        // 3. Emit FerroCrates.g.cs (all 184 FerroUI crates)
        var cratesOut = Path.Combine(avaloniaRoot, "src", "FerroUI.Avalonia.Crates", "Generated", "FerroCrates.g.cs");
        if (!checkOnly)
        {
            CrateCatalogEmitter.Emit(cratesJson, cratesOut);
        }
        else
        {
            var tmp = Path.GetTempFileName();
            CrateCatalogEmitter.Emit(cratesJson, tmp);
            var expected = File.ReadAllText(tmp);
            File.Delete(tmp);
            WriteOrCheck(cratesOut, expected, true, ref staleCount);
        }

        // 4. Load upstream Avalonia 12.2.1 assemblies via MetadataLoadContext
        var upstreamDlls = CollectAssemblies(upstreamDir);
        var coreDir = Path.GetDirectoryName(typeof(object).Assembly.Location)!;
        var coreDlls = Directory.GetFiles(coreDir, "*.dll");
        var resolver = new PathAssemblyResolver(coreDlls.Concat(upstreamDlls.Values).Distinct(StringComparer.OrdinalIgnoreCase));
        using var mlc = new MetadataLoadContext(resolver, "System.Private.CoreLib");

        PlainCode.Context = mlc;
        var abi = fullModel != null ? AbiModel.Load(fullModel, repoRoot, BindReport.Crates) : null;
        var binders = new List<(string Assembly, string Directory, AbiBinder Binder)>();
        var bindTable = BindTable.Load(Path.Combine(avaloniaRoot, "bind.json"));
        if (reportOnly) return BindReport.Run(abi!, repoRoot, TargetAssemblies.Where(upstreamDlls.ContainsKey).Select(n => mlc.LoadFromAssemblyPath(upstreamDlls[n])).ToList());

        var guesses = new List<string>();
        var links = LinkedSource.Load(Path.Combine(avaloniaRoot, "links.props"), Path.Combine(repoRoot, "third_party", "Avalonia", "src"));
        var originals = new OriginalSource(Path.Combine(avaloniaRoot, "originals.json"), Path.Combine(repoRoot, "third_party", "Avalonia", "src"));
        var words = links.Words(avaloniaRoot, originals.Files);
        var linked = new List<string>();
        // The numbers of the peers and of their members, which the packages with peers of their own need too.
        var peers = new RuntimeKernelIndex();
        peers.Add(Path.Combine(avaloniaRoot, "src", "Avalonia.Controls", "Runtime", "Peers.g.cs"));
        int totalTypes = 0, totalMembers = 0, totalAssemblies = 0;

        foreach (var asmName in TargetAssemblies)
        {
            var windowing = bindTable.Windowing.TryGetValue(asmName, out var platforms) ? WindowingEmitter.Emit(platforms) : null;
            if (windowing != null) WriteOrCheck(Path.Combine(avaloniaRoot, "src", asmName, "Generated", "Windowing.g.cs"), windowing, checkOnly, ref staleCount);
            if (!upstreamDlls.TryGetValue(asmName, out var dllPath))
            {
                Console.WriteLine($"[SKIP] Upstream assembly not found: {asmName}");
                continue;
            }

            var projDir = Path.Combine(avaloniaRoot, "src", asmName);
            var runtimeDir = Path.Combine(projDir, "Runtime");
            var kernel = RuntimeKernelIndex.ScanDirectory(runtimeDir);
            if (windowing != null) kernel.Add(Microsoft.CodeAnalysis.CSharp.SyntaxFactory.ParseCompilationUnit(windowing));
            links.Declare(asmName, kernel);
            var genDir = Path.Combine(projDir, "Generated");
            var asm = mlc.LoadFromAssemblyPath(dllPath);
            var named = asm.GetTypes().Where(t => t.IsVisible || bindTable.Internals.Contains(t.FullName ?? "")).ToArray();
            ShimEmitter Emitter(RuntimeKernelIndex of)
            {
                var made = new ShimEmitter(asmName, ferroModel, of, facts, bindTable) { Library = Path.Combine(avaloniaRoot, "native", "src"), Named = words, PeerNumbers = peers };
                if (abi != null) made.Bind(new AbiBinder(abi, made.FormatType, bindTable));
                return made;
            }
            // What the generator writes as it is does not come from the originals, and nobody has to write it.
            var here = kernel;
            originals.Write(asmName, kernel = here.Copy(), named);
            var plain = Emitter(kernel).WrittenToo(kernel.ExplicitMembers.ToHashSet(StringComparer.Ordinal), asm);
            foreach (var name in plain.Keys.Where(here.ExplicitMembers.Contains).Order()) Console.WriteLine($"written in Runtime/ too: {name}");
            List<(string Name, string Code)> taken;
            ShimEmitter emitter;
            // Without a member another one may be a guess, or the whole type.
            for (; ;)
            {
                taken = originals.Write(asmName, kernel = here.Copy(), named, plain);
                emitter = Emitter(kernel);
                var again = emitter.WrittenToo(kernel.LeftMembers, asm);
                if (kernel.LeftMembers.Count(name => again.GetValueOrDefault(name) != plain[name] && plain.Remove(name)) == 0) break;
            }
            foreach (var (name, code) in taken) WriteOrCheck(Path.Combine(genDir, "Originals", name), code, checkOnly, ref staleCount);
            foreach (var left in Directory.Exists(Path.Combine(genDir, "Originals")) ? Directory.GetFiles(Path.Combine(genDir, "Originals")) : [])
                if (!taken.Exists(one => one.Name == Path.GetFileName(left)))
                    if (checkOnly) staleCount++; else File.Delete(left);

            var fwds = ReadForwardedTypes(dllPath);

            var attrCode = emitter.EmitAssemblyAttributes(asm, fwds);
            var typesCode = emitter.EmitAssemblyTypes(asm);
            if (asmName is "Avalonia.Base" or "Avalonia.Controls" or "Avalonia.Controls.ColorPicker" or "Avalonia.Themes.Fluent" && emitter.Binder is { } elements) typesCode = ElementBinder.Fill(typesCode, asm, elements, abi!, emitter.FormatType, bindTable);
            else typesCode = ElementBinder.WithAccessors(typesCode);

            WriteOrCheck(Path.Combine(genDir, "AssemblyInfo.g.cs"), attrCode, checkOnly, ref staleCount);
            WriteOrCheck(Path.Combine(genDir, $"{asmName}.g.cs"), typesCode, checkOnly, ref staleCount);
            if (links.Documents(asmName) is { } documents) WriteOrCheck(Path.Combine(genDir, "OwnDocuments.g.cs"), documents, checkOnly, ref staleCount);
            if (asmName is "Avalonia.Base" or "Avalonia.Controls" or "Avalonia.Controls.ColorPicker" && emitter.Binder is { } known) WriteOrCheck(Path.Combine(genDir, "FerroClasses.g.cs"), ElementBinder.EmitClasses(asm, known, ferroModel, emitter.FormatType, kernel.LinkedTypes), checkOnly, ref staleCount);
            if (emitter.EmitStarts(asm) is { } starts) WriteOrCheck(Path.Combine(genDir, "Starts.g.cs"), starts, checkOnly, ref staleCount);

            emitter.Binder?.Used.UnionWith(bindTable.Calls.GetValueOrDefault(asmName, []));
            if (emitter.Binder is { Used.Count: > 0 } binder) binders.Add((asmName, genDir, binder));
            totalAssemblies++;
            totalTypes += emitter.EmittedTypes;
            totalMembers += emitter.EmittedMembers;
            guesses.AddRange(emitter.Guessed);
            if (emitter.Binder?.InPlaceMembers > 0) Console.WriteLine($"{asmName}: {emitter.Binder.InPlaceMembers} members are written in place");
            foreach (var name in emitter.Unsure.Distinct()) Console.WriteLine($"not known: {name.Replace('\t', '.')}");
            if (linkedReport != null)
                foreach (var (file, types) in links.Files(asmName))
                {
                    var missing = string.Join("; ", emitter.MissingWithout(types, asm));
                    linked.Add($"{(missing.Length == 0 ? "whole" : "needs")}\t{asmName}\t{file}\t{missing}");
                }
            if (emitter.PlainMembers > 0) Console.WriteLine($"{asmName}: {emitter.PlainMembers} members are plain");
            Console.WriteLine($"Generated {asmName,-32} types={emitter.EmittedTypes,4} members={emitter.EmittedMembers,5} fwds={fwds.Count,2}");
        }

        if (linkedReport != null) File.WriteAllLines(linkedReport, linked);
        // For those who look for handwritten members the generator has by now.
        if (Environment.GetEnvironmentVariable("GUESSED") is { } guessed) File.WriteAllLines(guessed, guesses);
        if (binders.Count > 0)
        {
            var kernelBinder = new AbiBinder(abi!, static t => t.FullName!, bindTable);
            kernelBinder.Used.UnionWith(bindTable.Kernel);
            var enums = upstreamDlls.Values.Where(p => TargetAssemblies.Contains(Path.GetFileNameWithoutExtension(p))).SelectMany(p => mlc.LoadFromAssemblyPath(p).GetExportedTypes())
                .Where(t => t.IsEnum && kernelBinder.Same(t)).Select(static t => t.FullName!).Distinct().Order(StringComparer.Ordinal);
            WriteOrCheck(Path.Combine(avaloniaRoot, "src", "FerroUI.Avalonia.Interop", "Generated", "FerroEnums.g.cs"), $$"""
                // <auto-generated/>
                namespace FerroUI.Avalonia.Interop;

                /// <summary>The enumerations whose members have the same numbers in FerroUI.</summary>
                public static class FerroEnums
                {
                    private static readonly global::System.Collections.Generic.HashSet<string> s_same = new(global::System.StringComparer.Ordinal)
                    {
                {{string.Concat(enums.Select(static e => $"        \"{e}\",\n"))}}    };

                    public static bool AreSame(string name) => s_same.Contains(name);
                }

                """, checkOnly, ref staleCount);
            binders.Add(("FerroUI.Avalonia.Interop", Path.Combine(avaloniaRoot, "src", "FerroUI.Avalonia.Interop", "Generated"), kernelBinder));
            var table = binders.SelectMany(static b => b.Binder.Used).Distinct().Order(StringComparer.Ordinal).ToArray();
            var fingerprint = binders[0].Binder.Fingerprint(table);
            foreach (var (assembly, directory, binder) in binders)
                WriteOrCheck(Path.Combine(directory, "FerroAbi.g.cs"), binder.EmitFunctions(ShimEmitter.AbiSpace(assembly), binder.Used, table, fingerprint), checkOnly, ref staleCount);
            WriteOrCheck(Path.Combine(avaloniaRoot, "native", "src", "bound.rs"), binders[0].Binder.EmitTable(table, fingerprint), checkOnly, ref staleCount);
            foreach (var line in binders.SelectMany(static b => b.Binder.Unbound)) Console.WriteLine($"not bound: {line}");
            Console.WriteLine($"{table.Length} functions of the C ABI are called.");
        }

        Console.WriteLine($"\nSummary: {totalAssemblies} assemblies, {totalTypes} types, {totalMembers} members generated.");
        if (checkOnly && staleCount > 0)
        {
            Console.Error.WriteLine($"FAILED: {staleCount} generated files are out of date.");
            return 1;
        }
        return 0;
    }

    private static int GenerateSkiaSharp(string repoRoot, string skiaDll, bool checkOnly)
    {
        var skiaRoot = Path.Combine(repoRoot, "bindings", "skia");
        var avaloniaKeyPath = Path.Combine(repoRoot, "bindings", "avalonia", "keys", "AvaloniaPublicKey.snk");
        var avaloniaPkHex = File.Exists(avaloniaKeyPath)
            ? Convert.ToHexString(File.ReadAllBytes(avaloniaKeyPath)).ToLowerInvariant()
            : "";

        var coreDir = Path.GetDirectoryName(typeof(object).Assembly.Location)!;
        var coreDlls = Directory.GetFiles(coreDir, "*.dll");
        var resolver = new PathAssemblyResolver(coreDlls.Append(skiaDll).Distinct(StringComparer.OrdinalIgnoreCase));
        using var mlc = new MetadataLoadContext(resolver, "System.Private.CoreLib");

        var projDir = Path.Combine(skiaRoot, "src", "SkiaSharp");
        var runtimeDir = Path.Combine(projDir, "Runtime");
        var kernel = RuntimeKernelIndex.ScanDirectory(runtimeDir, "FERRO_SKIA_V4");
        var modelPath = Path.Combine(repoRoot, "bindings", "model", "ferroui-api.json");
        var ferroModel = FerroApiModel.Load(modelPath);

        var asm = mlc.LoadFromAssemblyPath(skiaDll);
        var emitter = new ShimEmitter("SkiaSharp", ferroModel, kernel, new PropertyFacts(), new BindTable());
        var typesCode = emitter.EmitAssemblyTypes(asm);

        var attrSb = new System.Text.StringBuilder();
        attrSb.AppendLine("// <auto-generated>");
        attrSb.AppendLine("// Generated by FerroUI.Avalonia.Generator for SkiaSharp (SkiaSharp v3 3.119.4 + v4 4.159.0 + Graphite 100% API surface).");
        attrSb.AppendLine("// </auto-generated>");
        attrSb.AppendLine("#pragma warning disable");
        attrSb.AppendLine();
        if (!string.IsNullOrEmpty(avaloniaPkHex))
        {
            attrSb.AppendLine($"[assembly: global::System.Runtime.CompilerServices.InternalsVisibleTo(\"Avalonia.Skia, PublicKey={avaloniaPkHex}\")]");
        }

        int staleCount = 0;
        var genDir = Path.Combine(projDir, "Generated");
        WriteOrCheck(Path.Combine(genDir, "AssemblyInfo.g.cs"), attrSb.ToString(), checkOnly, ref staleCount);
        WriteOrCheck(Path.Combine(genDir, "SkiaSharp.g.cs"), typesCode, checkOnly, ref staleCount);

        Console.WriteLine($"Generated {"SkiaSharp",-32} types={emitter.EmittedTypes,4} members={emitter.EmittedMembers,5}");
        if (checkOnly && staleCount > 0)
        {
            Console.Error.WriteLine($"FAILED: {staleCount} generated SkiaSharp files are out of date.");
            return 1;
        }
        return 0;
    }

    /// <summary>A member with room for a text on its stack need not clear that: what crosses is written before it is read, or its call fails.</summary>
    private static readonly System.Text.RegularExpressions.Regex s_withRoom = new(@"^( +)((?:public|internal|protected|private) [^\n]*stackalloc byte\[256\])", System.Text.RegularExpressions.RegexOptions.Multiline);

    private static void WriteOrCheck(string path, string content, bool checkOnly, ref int staleCount)
    {
        content = s_withRoom.Replace(content, "$1[global::System.Runtime.CompilerServices.SkipLocalsInit] $2");
        if (checkOnly)
        {
            if (!File.Exists(path) || File.ReadAllText(path) != content)
            {
                Console.Error.WriteLine($"Stale: {path}");
                staleCount++;
            }
            return;
        }
        Directory.CreateDirectory(Path.GetDirectoryName(path)!);
        File.WriteAllText(path, content);
    }

    private static Dictionary<string, string> CollectAssemblies(string rootDir)
    {
        var map = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
        foreach (var dll in Directory.GetFiles(rootDir, "*.dll", SearchOption.AllDirectories).OrderBy(x => x))
        {
            var name = Path.GetFileNameWithoutExtension(dll);
            if (!map.ContainsKey(name) || dll.Contains("/lib/", StringComparison.Ordinal))
                map[name] = dll;
        }
        return map;
    }

    private static List<string> ReadForwardedTypes(string dllPath)
    {
        var list = new List<string>();
        using var fs = File.OpenRead(dllPath);
        using var pe = new PEReader(fs);
        var mr = pe.GetMetadataReader();
        foreach (var eh in mr.ExportedTypes)
        {
            var et = mr.GetExportedType(eh);
            if (et.IsForwarder)
            {
                var ns = mr.GetString(et.Namespace);
                var name = mr.GetString(et.Name);
                list.Add(string.IsNullOrEmpty(ns) ? name : $"{ns}.{name}");
            }
        }
        return list;
    }
}
